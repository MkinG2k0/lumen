#include "ui.h"

#include <math.h>
#include <stdio.h>
#include <string.h>

#include "touch.h"

static uint16_t COL_VOID = RGB565(9, 9, 11);
static uint16_t COL_PANEL = RGB565(16, 16, 18);
static uint16_t COL_RAISED = RGB565(24, 24, 27);
static uint16_t COL_INK = RGB565(244, 244, 245);
static uint16_t COL_MUTED = RGB565(161, 161, 170);
static uint16_t COL_FAINT = RGB565(113, 113, 122);
static uint16_t COL_LINE = RGB565(42, 42, 46);
static uint16_t COL_SIGNAL = RGB565(213, 221, 208);

static const uint8_t *FONT_SM = u8g2_font_8x13_t_cyrillic;
static const uint8_t *FONT_MD = u8g2_font_10x20_t_cyrillic;
static const uint8_t *FONT_NUM = u8g2_font_logisoso42_tn;
static uint8_t FONT_KIND = 1;

static void bindTheme(const PanelLayout &layout) {
    const PanelTheme &theme = layout.theme;
    COL_VOID = theme.bg;
    COL_PANEL = theme.card;
    COL_RAISED = theme.raised;
    COL_INK = theme.ink;
    COL_MUTED = theme.muted;
    COL_FAINT = theme.faint;
    COL_LINE = theme.line;
    COL_SIGNAL = theme.accent;
    FONT_KIND = theme.font > 2 ? 1 : theme.font;
    if (FONT_KIND == 0) {
        FONT_SM = u8g2_font_6x12_t_cyrillic;
        FONT_MD = u8g2_font_8x13_t_cyrillic;
        FONT_NUM = u8g2_font_logisoso32_tn;
    } else if (FONT_KIND == 2) {
        FONT_SM = u8g2_font_10x20_t_cyrillic;
        FONT_MD = u8g2_font_10x20_t_cyrillic;
        FONT_NUM = u8g2_font_logisoso54_tn;
    } else {
        FONT_SM = u8g2_font_8x13_t_cyrillic;
        FONT_MD = u8g2_font_10x20_t_cyrillic;
        FONT_NUM = u8g2_font_logisoso42_tn;
    }
}

static Arduino_RGB_Display *fbPanel = nullptr;

extern "C" int Cache_WriteBack_Addr(uint32_t addr, uint32_t size);

struct Cell {
    int index;
    int x;
    int y;
    int w;
    int h;
};

static void flushRows(int y, int h) {
    if (!fbPanel || h <= 0) {
        return;
    }
    if (y < 0) {
        h += y;
        y = 0;
    }
    if (y >= 480 || h <= 0) {
        return;
    }
    if (y + h > 480) {
        h = 480 - y;
    }
    uint16_t *fb = fbPanel->getFramebuffer();
    Cache_WriteBack_Addr(reinterpret_cast<uint32_t>(fb + static_cast<int32_t>(y) * 800), static_cast<uint32_t>(h) * 800 * 2);
}

// Живой кадр панели нельзя затирать и рисовать заново: контроллер читает его
// одновременно с записью, и раз в секунду стекло моргает. Полосы собираются в SRAM.
static constexpr int SCR_W = 776;
static constexpr int SCR_H = 40;

class BoundCanvas : public Arduino_Canvas {
public:
    BoundCanvas(int16_t w, int16_t h) : Arduino_Canvas(w, h, nullptr) {}
    void attach(uint16_t *buf) { _framebuffer = buf; }
};

class Band : public Arduino_GFX {
public:
    Band(Arduino_Canvas *dst, int ox, int oy, int w, int h)
        : Arduino_GFX(800, 480), dst(dst), ox(ox), oy(oy), bw(w), bh(h) {
        setUTF8Print(true);
        setTextWrap(false);
    }

    bool begin(int32_t speed = GFX_NOT_DEFINED) override {
        (void)speed;
        return true;
    }

    void writePixelPreclipped(int16_t x, int16_t y, uint16_t color) override {
        int lx = x - ox;
        int ly = y - oy;
        if (lx < 0 || ly < 0 || lx >= bw || ly >= bh) {
            return;
        }
        dst->writePixel(lx, ly, color);
    }

    void writeFastHLine(int16_t x, int16_t y, int16_t w, uint16_t color) override {
        writeFillRectPreclipped(x, y, w, 1, color);
    }

    void writeFastVLine(int16_t x, int16_t y, int16_t h, uint16_t color) override {
        writeFillRectPreclipped(x, y, 1, h, color);
    }

    void writeFillRectPreclipped(int16_t x, int16_t y, int16_t w, int16_t h, uint16_t color) override {
        int x0 = x - ox;
        int y0 = y - oy;
        int x1 = x0 + w;
        int y1 = y0 + h;
        if (x0 < 0) x0 = 0;
        if (y0 < 0) y0 = 0;
        if (x1 > bw) x1 = bw;
        if (y1 > bh) y1 = bh;
        if (x0 >= x1 || y0 >= y1) {
            return;
        }
        dst->fillRect(x0, y0, x1 - x0, y1 - y0, color);
    }

private:
    Arduino_Canvas *dst;
    int ox;
    int oy;
    int bw;
    int bh;
};

static uint16_t *scratchMem = nullptr;
static BoundCanvas *scratch = nullptr;
static uint16_t *frameMem = nullptr;
static BoundCanvas *frame = nullptr;
static uint32_t savedSig[6] = {};
static uint8_t savedPage = 255;

struct Box {
    int x;
    int y;
    int w;
    int h;
};

static uint32_t fnv(uint32_t hash, const void *data, size_t size) {
    const auto *bytes = static_cast<const uint8_t *>(data);
    for (size_t i = 0; i < size; i++) {
        hash = (hash ^ bytes[i]) * 16777619u;
    }
    return hash;
}

static uint32_t hashNum(uint32_t hash, float value) {
    int32_t shown = isnan(value) ? -99999 : static_cast<int32_t>(lroundf(value));
    return fnv(hash, &shown, sizeof(shown));
}

static uint32_t widgetSig(const PanelWidget &widget, const HostStats &stats) {
    uint8_t alive = linkAlive(stats) ? 1 : 0;
    uint32_t hash = fnv(2166136261u, &widget.kind, sizeof(widget.kind));
    hash = fnv(hash, &alive, 1);
    switch (widget.kind) {
    case WidgetKind::Clock:
        hash = fnv(hash, stats.clock, strnlen(stats.clock, sizeof(stats.clock)));
        return fnv(hash, stats.sec, strnlen(stats.sec, sizeof(stats.sec)));
    case WidgetKind::Date:
        hash = fnv(hash, stats.day, strnlen(stats.day, sizeof(stats.day)));
        return fnv(hash, stats.wday, strnlen(stats.wday, sizeof(stats.wday)));
    case WidgetKind::Weather:
        hash = hashNum(hash, stats.weatherTemp);
        hash = hashNum(hash, stats.weatherHum);
        hash = fnv(hash, stats.weatherText, strnlen(stats.weatherText, sizeof(stats.weatherText)));
        return fnv(hash, stats.weatherPlace, strnlen(stats.weatherPlace, sizeof(stats.weatherPlace)));
    case WidgetKind::Cpu:
        hash = hashNum(hash, stats.cpu);
        hash = hashNum(hash, stats.cpuTemp);
        hash = hashNum(hash, stats.cpuWatts);
        return fnv(hash, &stats.cpuMhz, sizeof(stats.cpuMhz));
    case WidgetKind::Gpu:
        hash = hashNum(hash, stats.gpuLoad);
        hash = hashNum(hash, stats.gpuTemp);
        hash = hashNum(hash, stats.gpuWatts);
        return fnv(hash, stats.gpu, strnlen(stats.gpu, sizeof(stats.gpu)));
    case WidgetKind::Ram:
        hash = fnv(hash, &stats.memUsed, sizeof(stats.memUsed));
        return fnv(hash, &stats.memTotal, sizeof(stats.memTotal));
    case WidgetKind::Vram:
        hash = fnv(hash, &stats.gpuMemUsed, sizeof(stats.gpuMemUsed));
        return fnv(hash, &stats.gpuMemTotal, sizeof(stats.gpuMemTotal));
    case WidgetKind::Disk:
        hash = fnv(hash, &stats.diskUsed, sizeof(stats.diskUsed));
        return fnv(hash, &stats.diskTotal, sizeof(stats.diskTotal));
    case WidgetKind::Cores: {
        uint8_t cores = stats.coreCount > HOST_CORES ? HOST_CORES : stats.coreCount;
        hash = fnv(hash, &cores, sizeof(cores));
        for (uint8_t i = 0; i < cores; i++) {
            hash = hashNum(hash, stats.cores[i]);
        }
        return hash;
    }
    case WidgetKind::Uptime: {
        uint32_t minute = stats.uptime / 60;
        return fnv(hash, &minute, sizeof(minute));
    }
    case WidgetKind::Host:
        return fnv(hash, stats.host, strnlen(stats.host, sizeof(stats.host)));
    case WidgetKind::Cursor:
        hash = fnv(hash, &stats.cursorKnown, sizeof(stats.cursorKnown));
        hash = fnv(hash, &stats.cursorUnlimited, sizeof(stats.cursorUnlimited));
        hash = hashNum(hash, stats.cursorTotal);
        hash = hashNum(hash, stats.cursorAuto);
        hash = hashNum(hash, stats.cursorApi);
        return fnv(hash, stats.cursorEnd, strnlen(stats.cursorEnd, sizeof(stats.cursorEnd)));
    case WidgetKind::Grok:
        hash = hashNum(hash, stats.grokPercent);
        return fnv(hash, stats.grokEnd, strnlen(stats.grokEnd, sizeof(stats.grokEnd)));
    case WidgetKind::Text:
        return fnv(hash, widget.label, strnlen(widget.label, sizeof(widget.label)));
    case WidgetKind::Board: {
        int temp = static_cast<int>(temperatureRead());
        uint32_t heapKb = static_cast<uint32_t>(ESP.getFreeHeap() / 1024);
        uint32_t psramKb = static_cast<uint32_t>(ESP.getFreePsram() / 1024);
        hash = fnv(hash, &temp, sizeof(temp));
        hash = fnv(hash, &heapKb, sizeof(heapKb));
        return fnv(hash, &psramKb, sizeof(psramKb));
    }
    }
    return hash;
}

static void remember(uint8_t page, const PanelPage &shown, const HostStats &stats) {
    savedPage = page;
    for (uint8_t i = 0; i < shown.count && i < 6; i++) {
        savedSig[i] = widgetSig(shown.widgets[i], stats);
    }
}

static Box clampBox(Box box) {
    if (box.x < 0) {
        box.w += box.x;
        box.x = 0;
    }
    if (box.y < 0) {
        box.h += box.y;
        box.y = 0;
    }
    if (box.x + box.w > 800) {
        box.w = 800 - box.x;
    }
    if (box.y + box.h > 480) {
        box.h = 480 - box.y;
    }
    if (box.w > SCR_W) {
        box.w = SCR_W;
    }
    if (box.w < 1 || box.h < 1) {
        box.w = 0;
        box.h = 0;
    }
    return box;
}

static Box valueBox(const Cell &cell, WidgetKind kind) {
    if (kind == WidgetKind::Clock && cell.h >= 110) {
        int hw = 52;
        int gap = 28;
        int baseline = cell.y + cell.h / 2 + 8;
        int sx = cell.x + (cell.w - hw - gap - hw) / 2;
        return clampBox({sx - 28, baseline - 52, hw + gap + hw + 56, 92});
    }
    // до низа карточки: caption baseline ≈ h-12 + descent
    return clampBox({cell.x + 8, cell.y + 30, cell.w - 16, cell.h - 34});
}

static void paintBand(int x, int y, int w, int h) {
    if (!fbPanel || !scratch) {
        return;
    }
    uint16_t *fb = fbPanel->getFramebuffer();
    uint16_t *src = scratch->getFramebuffer();
    if (!fb || !src) {
        return;
    }
    for (int row = 0; row < h; row++) {
        uint16_t *dst = fb + (static_cast<int32_t>(y) + row) * 800 + x;
        const uint16_t *from = src + row * SCR_W;
        size_t bytes = static_cast<size_t>(w) * 2;
        if (memcmp(dst, from, bytes) == 0) {
            continue;
        }
        memcpy(dst, from, bytes);
        uintptr_t start = reinterpret_cast<uintptr_t>(dst) & ~31u;
        uintptr_t end = (reinterpret_cast<uintptr_t>(dst) + bytes + 31u) & ~31u;
        Cache_WriteBack_Addr(static_cast<uint32_t>(start), static_cast<uint32_t>(end - start));
    }
}

template <typename Draw>
static void compose(Box box, uint16_t bg, Draw draw) {
    if (!scratch || box.w < 1 || box.h < 1) {
        return;
    }
    for (int row = 0; row < box.h; row += SCR_H) {
        int band = box.h - row;
        if (band > SCR_H) {
            band = SCR_H;
        }
        scratch->fillRect(0, 0, box.w, band, bg);
        Band view(scratch, box.x, box.y + row, box.w, band);
        draw(&view);
        paintBand(box.x, box.y + row, box.w, band);
    }
}

static void publishFrame() {
    if (!frame || !fbPanel) {
        return;
    }
    uint16_t *src = frame->getFramebuffer();
    uint16_t *dst = fbPanel->getFramebuffer();
    if (!src || !dst) {
        return;
    }
    size_t bytes = 800u * 480u * 2u;
    memcpy(dst, src, bytes);
    Cache_WriteBack_Addr(reinterpret_cast<uint32_t>(dst), static_cast<uint32_t>(bytes));
}

static BoundCanvas *makeCanvas(int width, int height, uint32_t caps, uint16_t **mem) {
    size_t bytes = static_cast<size_t>(width) * static_cast<size_t>(height) * 2u;
    *mem = static_cast<uint16_t *>(heap_caps_aligned_alloc(32, bytes, caps));
    if (!*mem) {
        return nullptr;
    }
    auto *canvas = new BoundCanvas(width, height);
    canvas->attach(*mem);
    if (!canvas->begin()) {
        return nullptr;
    }
    if (canvas->getFramebuffer() != *mem) {
        *mem = canvas->getFramebuffer();
    }
    canvas->setUTF8Print(true);
    canvas->setTextWrap(false);
    return canvas;
}

void uiAttach(Arduino_RGB_Display *panel) {
    fbPanel = panel;
    if (!scratch) {
        scratch = makeCanvas(SCR_W, SCR_H, MALLOC_CAP_INTERNAL | MALLOC_CAP_8BIT, &scratchMem);
    }
    if (!scratch) {
        scratch = makeCanvas(SCR_W, SCR_H, MALLOC_CAP_SPIRAM | MALLOC_CAP_8BIT, &scratchMem);
    }
    if (!frame) {
        frame = makeCanvas(800, 480, MALLOC_CAP_SPIRAM | MALLOC_CAP_8BIT, &frameMem);
    }
}

static void serialWriteAll(const uint8_t *data, size_t n) {
    size_t off = 0;
    while (off < n) {
        size_t chunk = n - off;
        if (chunk > 512) {
            chunk = 512;
        }
        size_t wrote = Serial.write(data + off, chunk);
        if (wrote == 0) {
            delay(1);
            continue;
        }
        off += wrote;
    }
}

void uiSendSnap(uint8_t scale) {
    if (scale != 2 && scale != 4) {
        scale = 2;
    }
    if (!fbPanel) {
        Serial.println("FRAME ERR no-panel");
        return;
    }
    uint16_t *src = fbPanel->getFramebuffer();
    if (!src) {
        Serial.println("FRAME ERR no-fb");
        return;
    }
    const int dw = 800 / scale;
    const int dh = 480 / scale;
    const size_t bytes = static_cast<size_t>(dw) * static_cast<size_t>(dh) * 2u;
    Serial.printf("FRAME %d %d 565 %u\n", dw, dh, static_cast<unsigned>(bytes));
    uint8_t row[400 * 2];
    for (int y = 0; y < dh; y++) {
        const int sy = y * scale;
        uint8_t *out = row;
        for (int x = 0; x < dw; x++) {
            const uint16_t px = src[sy * 800 + x * scale];
            out[0] = static_cast<uint8_t>(px & 0xFF);
            out[1] = static_cast<uint8_t>(px >> 8);
            out += 2;
        }
        serialWriteAll(row, static_cast<size_t>(dw) * 2u);
        if ((y & 7) == 0) {
            delay(0);
        }
    }
    Serial.println("ENDFRAME");
}

static void paint(Arduino_GFX *gfx, const uint8_t *font, int16_t x, int16_t baseline, uint16_t color, const char *text) {
    gfx->setFont(font);
    gfx->setTextColor(color);
    gfx->setCursor(x, baseline);
    gfx->print(text);
}

static void show(char *out, size_t n, const char *src) {
    snprintf(out, n, "%s", src);
    for (char *p = out; *p; p++) {
        if (*p == '_') {
            *p = ' ';
        }
    }
    if (strcmp(out, "na") == 0) {
        out[0] = 0;
    }
}

static void pct(char *out, size_t n, float value) {
    if (isnan(value)) snprintf(out, n, "--");
    else snprintf(out, n, "%.0f", value);
}

static void spaceText(char *out, size_t n, uint64_t used, uint64_t total) {
    if (total == 0) {
        snprintf(out, n, "--");
        return;
    }
    bool tb = total >= (1ull << 40);
    double div = tb ? 1099511627776.0 : 1073741824.0;
    snprintf(out, n, "%.1f / %.1f %s", used / div, total / div, tb ? "ТБ" : "ГБ");
}

static float ratio(uint64_t used, uint64_t total) {
    if (total == 0) {
        return NAN;
    }
    return 100.0f * static_cast<float>(used) / static_cast<float>(total);
}

static int prefer(WidgetKind kind) {
    switch (kind) {
    case WidgetKind::Clock:
    case WidgetKind::Cores:
        return 220;
    case WidgetKind::Cpu:
    case WidgetKind::Gpu:
    case WidgetKind::Cursor:
    case WidgetKind::Grok:
    case WidgetKind::Weather:
        return 168;
    case WidgetKind::Ram:
    case WidgetKind::Vram:
    case WidgetKind::Disk:
        return 124;
    default:
        return 96;
    }
}

static int pack(const PanelPage &page, Cell *cells) {
    struct Row {
        int a;
        int b;
        int h;
    };
    Row rows[6];
    int n = 0;
    int i = 0;
    while (i < page.count && n < 6) {
        bool pair = page.widgets[i].half && i + 1 < page.count && page.widgets[i + 1].half;
        rows[n].a = i;
        rows[n].b = pair ? i + 1 : -1;
        int ha = prefer(page.widgets[i].kind);
        int hb = pair ? prefer(page.widgets[i + 1].kind) : ha;
        rows[n].h = ha > hb ? ha : hb;
        i += pair ? 2 : 1;
        n++;
    }
    if (n == 0) {
        return 0;
    }
    int gap = 8;
    int sum = (n - 1) * gap;
    for (int r = 0; r < n; r++) {
        sum += rows[r].h;
    }
    int extra = 422 - sum;
    if (extra > 0) {
        int best = 0;
        for (int r = 1; r < n; r++) {
            if (rows[r].h > rows[best].h) {
                best = r;
            }
        }
        rows[best].h += extra;
    } else {
        int over = -extra;
        while (over > 0) {
            int best = 0;
            for (int r = 1; r < n; r++) {
                if (rows[r].h > rows[best].h) {
                    best = r;
                }
            }
            if (rows[best].h <= 72) {
                break;
            }
            rows[best].h--;
            over--;
        }
    }
    int y = 46;
    int count = 0;
    for (int r = 0; r < n; r++) {
        if (rows[r].b < 0) {
            cells[count++] = {rows[r].a, 12, y, 776, rows[r].h};
        } else {
            cells[count++] = {rows[r].a, 12, y, 382, rows[r].h};
            cells[count++] = {rows[r].b, 406, y, 382, rows[r].h};
        }
        y += rows[r].h + gap;
    }
    return count;
}

static const char *labelOf(WidgetKind kind) {
    switch (kind) {
    case WidgetKind::Clock: return "время";
    case WidgetKind::Date: return "дата";
    case WidgetKind::Weather: return "погода";
    case WidgetKind::Cpu: return "процессор";
    case WidgetKind::Gpu: return "видеокарта";
    case WidgetKind::Ram: return "память";
    case WidgetKind::Vram: return "видеопамять";
    case WidgetKind::Disk: return "диски";
    case WidgetKind::Cores: return "ядра";
    case WidgetKind::Uptime: return "включён";
    case WidgetKind::Host: return "компьютер";
    case WidgetKind::Cursor: return "лимит Cursor";
    case WidgetKind::Grok: return "лимит Grok";
    case WidgetKind::Board: return "плата";
    case WidgetKind::Text: return "";
    }
    return "";
}

static void card(Arduino_GFX *gfx, const Cell &cell) {
    gfx->fillRoundRect(cell.x, cell.y, cell.w, cell.h, 16, COL_PANEL);
    gfx->drawRoundRect(cell.x, cell.y, cell.w, cell.h, 16, COL_LINE);
}

static void caption(Arduino_GFX *gfx, const Cell &cell, const char *text) {
    // baseline у нижнего края: глифы растут вверх, под полоской нужно ~13–20px
    paint(gfx, FONT_SM, cell.x + 16, cell.y + cell.h - 12, COL_MUTED, text);
}

static void bar(Arduino_GFX *gfx, const Cell &cell, float value) {
    int x = cell.x + 16;
    // высота бара 12 + зазор + ascent FONT_SM (8x13 / 10x20)
    int y = cell.y + cell.h - (FONT_KIND == 2 ? 52 : 44);
    int w = cell.w - 32;
    gfx->fillRoundRect(x, y, w, 12, 6, COL_RAISED);
    if (isnan(value) || value <= 0) {
        return;
    }
    int fill = static_cast<int>(w * (value > 100 ? 100 : value) / 100.0f);
    if (fill < 8) {
        fill = 8;
    }
    gfx->fillRoundRect(x, y, fill, 12, 6, COL_SIGNAL);
}

static void bigNum(Arduino_GFX *gfx, const Cell &cell, const char *text, bool percent) {
    const uint8_t *font = cell.h >= 150 ? FONT_NUM : FONT_MD;
    int baseline = cell.h >= 150 ? cell.y + 96 : cell.y + 56;
    paint(gfx, font, cell.x + 16, baseline, COL_INK, text);
    if (percent) {
        paint(gfx, FONT_MD, gfx->getCursorX() + 4, baseline, COL_MUTED, "%");
    }
}

static void clockValue(Arduino_GFX *gfx, const Cell &cell, const HostStats &stats) {
    char hh[4] = "--";
    char mm[4] = "--";
    if (strlen(stats.clock) >= 5) {
        memcpy(hh, stats.clock, 2);
        hh[2] = 0;
        memcpy(mm, stats.clock + 3, 2);
        mm[2] = 0;
    }
    if (cell.h < 110) {
        char line[12];
        snprintf(line, sizeof(line), "%s:%s", hh, mm);
        paint(gfx, FONT_MD, cell.x + 16, cell.y + 58, COL_INK, line);
        return;
    }
    int hw = FONT_KIND == 0 ? 40 : FONT_KIND == 2 ? 66 : 52;
    int gap = FONT_KIND == 2 ? 36 : 28;
    int baseline = cell.y + cell.h / 2 + 8;
    int sx = cell.x + (cell.w - hw - gap - hw) / 2;
    paint(gfx, FONT_NUM, sx, baseline, COL_INK, hh);
    int cx = sx + hw + gap / 2;
    gfx->fillCircle(cx, baseline - 28, 3, COL_INK);
    gfx->fillCircle(cx, baseline - 12, 3, COL_INK);
    paint(gfx, FONT_NUM, sx + hw + gap, baseline, COL_INK, mm);
    if (stats.sec[0]) {
        paint(gfx, FONT_SM, cell.x + (cell.w - 16) / 2, baseline + 24, COL_MUTED, stats.sec);
    }
}

static void joined(char *out, size_t n, const char *a, const char *b, const char *c) {
    out[0] = 0;
    int used = 0;
    if (a && a[0]) used += snprintf(out + used, n - used, "%s", a);
    if (b && b[0]) used += snprintf(out + used, n - used, "%s%s", used ? "   " : "", b);
    if (c && c[0]) snprintf(out + used, n - used, "%s%s", used ? "   " : "", c);
    if (out[0] == 0) snprintf(out, n, "--");
}

static void metricValue(Arduino_GFX *gfx, const Cell &cell, const PanelWidget &widget, const HostStats &stats) {
    bool live = linkAlive(stats);
    char num[16];
    char line[72];
    char extra[48];
    switch (widget.kind) {
    case WidgetKind::Clock:
        clockValue(gfx, cell, stats);
        break;
    case WidgetKind::Date:
        paint(gfx, FONT_MD, cell.x + 16, cell.y + (cell.h >= 110 ? 78 : 56), COL_INK, stats.day[0] ? stats.day : "--");
        show(extra, sizeof(extra), stats.wday);
        caption(gfx, cell, extra[0] ? extra : "--");
        break;
    case WidgetKind::Weather:
        if (!live || isnan(stats.weatherTemp)) {
            show(line, sizeof(line), stats.weatherText);
            paint(gfx, FONT_MD, cell.x + 16, cell.y + 70, COL_INK, line[0] ? line : "нет данных");
        } else {
            snprintf(num, sizeof(num), "%.0f", stats.weatherTemp);
            bigNum(gfx, cell, num, false);
            paint(gfx, FONT_MD, gfx->getCursorX() + 6, cell.h >= 150 ? cell.y + 96 : cell.y + 56, COL_MUTED, "C");
            char place[32];
            show(place, sizeof(place), stats.weatherPlace);
            show(extra, sizeof(extra), stats.weatherText);
            char hum[16] = "";
            if (!isnan(stats.weatherHum)) snprintf(hum, sizeof(hum), "%.0f%%", stats.weatherHum);
            joined(line, sizeof(line), place, extra, hum);
            caption(gfx, cell, line);
        }
        break;
    case WidgetKind::Cpu:
        pct(num, sizeof(num), live ? stats.cpu : NAN);
        bigNum(gfx, cell, num, !isnan(live ? stats.cpu : NAN));
        if (!live) snprintf(line, sizeof(line), "--");
        else {
            char ghz[16] = "";
            char temp[16] = "";
            char watts[16] = "";
            if (stats.cpuMhz) snprintf(ghz, sizeof(ghz), "%.1f ГГц", stats.cpuMhz / 1000.0);
            if (!isnan(stats.cpuTemp)) snprintf(temp, sizeof(temp), "%.0f C", stats.cpuTemp);
            if (!isnan(stats.cpuWatts)) snprintf(watts, sizeof(watts), "%.0f Вт", stats.cpuWatts);
            joined(line, sizeof(line), ghz, temp, watts);
        }
        caption(gfx, cell, line);
        break;
    case WidgetKind::Gpu:
        pct(num, sizeof(num), live ? stats.gpuLoad : NAN);
        bigNum(gfx, cell, num, live && !isnan(stats.gpuLoad));
        show(extra, sizeof(extra), stats.gpu);
        if (!live) snprintf(line, sizeof(line), "--");
        else {
            char temp[16] = "";
            char watts[16] = "";
            if (!isnan(stats.gpuTemp)) snprintf(temp, sizeof(temp), "%.0f C", stats.gpuTemp);
            if (!isnan(stats.gpuWatts)) snprintf(watts, sizeof(watts), "%.0f Вт", stats.gpuWatts);
            joined(line, sizeof(line), extra, temp, watts);
        }
        caption(gfx, cell, line);
        break;
    case WidgetKind::Ram:
    case WidgetKind::Vram:
    case WidgetKind::Disk: {
        uint64_t used = widget.kind == WidgetKind::Ram ? stats.memUsed : widget.kind == WidgetKind::Vram ? stats.gpuMemUsed : stats.diskUsed;
        uint64_t total = widget.kind == WidgetKind::Ram ? stats.memTotal : widget.kind == WidgetKind::Vram ? stats.gpuMemTotal : stats.diskTotal;
        float load = live ? ratio(used, total) : NAN;
        pct(num, sizeof(num), load);
        bigNum(gfx, cell, num, !isnan(load));
        bar(gfx, cell, load);
        spaceText(line, sizeof(line), used, total);
        caption(gfx, cell, line);
        break;
    }
    case WidgetKind::Cores: {
        int count = live ? stats.coreCount : 0;
        if (count == 0) {
            paint(gfx, FONT_MD, cell.x + 16, cell.y + 64, COL_FAINT, "нет данных");
            break;
        }
        int cols = count <= 4 ? count : count <= 8 ? 4 : 8;
        if (cols < 1) cols = 1;
        int rows = (count + cols - 1) / cols;
        int innerW = cell.w - 24;
        int innerH = cell.h - 44;
        int cw = innerW / cols;
        int ch = innerH / rows;
        for (int n = 0; n < count; n++) {
            int col = n % cols;
            int row = n / cols;
            int x = cell.x + 12 + col * cw;
            int y = cell.y + 32 + row * ch;
            char id[4];
            snprintf(id, sizeof(id), "%d", n);
            paint(gfx, FONT_SM, x + 4, y + 14, COL_FAINT, id);
            float load = stats.cores[n];
            int bh = ch - 28;
            if (bh < 8) bh = 8;
            int bx = x + 4;
            int by = y + 18;
            int bw = cw - 12;
            if (bw < 8) bw = 8;
            gfx->fillRoundRect(bx, by, bw, bh, 4, COL_RAISED);
            int fill = static_cast<int>(bh * (load > 100 ? 100 : load) / 100.0f);
            if (fill > 0) gfx->fillRoundRect(bx, by + bh - fill, bw, fill, 4, COL_SIGNAL);
        }
        break;
    }
    case WidgetKind::Uptime: {
        unsigned hours = stats.uptime / 3600;
        unsigned mins = (stats.uptime % 3600) / 60;
        snprintf(line, sizeof(line), "%uч %uм", hours, mins);
        paint(gfx, FONT_MD, cell.x + 16, cell.y + (cell.h >= 110 ? 78 : 58), COL_INK, live ? line : "--");
        break;
    }
    case WidgetKind::Host:
        show(line, sizeof(line), stats.host);
        paint(gfx, FONT_MD, cell.x + 16, cell.y + (cell.h >= 110 ? 78 : 58), COL_INK, line[0] ? line : "--");
        break;
    case WidgetKind::Cursor:
        if (!live || !stats.cursorKnown) {
            paint(gfx, FONT_MD, cell.x + 16, cell.y + 70, COL_FAINT, "открой раздел Cursor");
        } else if (stats.cursorUnlimited) {
            paint(gfx, FONT_MD, cell.x + 16, cell.y + 78, COL_INK, "без лимита");
        } else {
            pct(num, sizeof(num), stats.cursorTotal);
            bigNum(gfx, cell, num, !isnan(stats.cursorTotal));
            bar(gfx, cell, stats.cursorTotal);
            char autoText[16] = "";
            char apiText[16] = "";
            if (!isnan(stats.cursorAuto)) snprintf(autoText, sizeof(autoText), "Auto %.0f", stats.cursorAuto);
            if (!isnan(stats.cursorApi)) snprintf(apiText, sizeof(apiText), "API %.0f", stats.cursorApi);
            char end[16] = "";
            if (stats.cursorEnd[0] && strcmp(stats.cursorEnd, "na") != 0) snprintf(end, sizeof(end), "до %s", stats.cursorEnd);
            joined(line, sizeof(line), autoText, apiText, end);
            caption(gfx, cell, line);
        }
        break;
    case WidgetKind::Grok:
        if (!live || isnan(stats.grokPercent)) {
            paint(gfx, FONT_MD, cell.x + 16, cell.y + 70, COL_FAINT, "нет ключа");
        } else {
            pct(num, sizeof(num), stats.grokPercent);
            bigNum(gfx, cell, num, true);
            bar(gfx, cell, stats.grokPercent);
            if (stats.grokEnd[0] && strcmp(stats.grokEnd, "na") != 0) snprintf(line, sizeof(line), "до %s", stats.grokEnd);
            else snprintf(line, sizeof(line), "неделя");
            caption(gfx, cell, line);
        }
        break;
    case WidgetKind::Text:
        show(line, sizeof(line), widget.label);
        paint(gfx, FONT_MD, cell.x + 16, cell.y + cell.h / 2 + 6, COL_INK, line[0] ? line : "...");
        break;
    case WidgetKind::Board:
        snprintf(line, sizeof(line), "%.0f C", temperatureRead());
        paint(gfx, FONT_MD, cell.x + 16, cell.y + 64, COL_INK, line);
        snprintf(line, sizeof(line), "heap %u КБ   psram %u КБ", static_cast<unsigned>(ESP.getFreeHeap() / 1024), static_cast<unsigned>(ESP.getFreePsram() / 1024));
        caption(gfx, cell, line);
        break;
    }
}

static void wipe(Arduino_GFX *gfx, const Cell &cell) {
    int y = cell.y + 30;
    int h = cell.h - 34;
    if (h < 8) {
        return;
    }
    gfx->fillRect(cell.x + 8, y, cell.w - 16, h, COL_PANEL);
}

static void headerChrome(Arduino_GFX *gfx, const PanelLayout &layout, uint8_t page) {
    const char *title = page < layout.count ? layout.pages[page].title : "панель";
    paint(gfx, FONT_MD, 16, 30, COL_INK, title);
    int count = layout.count;
    if (count > 6) count = 6;
    for (int i = 0; i < count; i++) {
        int x = 230 + i * 22;
        if (i == page) gfx->fillRoundRect(x, 18, 16, 8, 4, COL_SIGNAL);
        else gfx->fillRoundRect(x, 20, 16, 4, 2, COL_LINE);
    }
}

static void headerLive(Arduino_GFX *gfx, const HostStats &stats) {
    char right[40];
    if (!linkAlive(stats)) snprintf(right, sizeof(right), "нет связи");
    else if (stats.sec[0]) snprintf(right, sizeof(right), "%s  %s:%s", stats.day, stats.clock, stats.sec);
    else snprintf(right, sizeof(right), "%s  %s", stats.day, stats.clock);
    gfx->fillRect(470, 8, 314, 26, COL_VOID);
    paint(gfx, FONT_SM, 488, 28, linkAlive(stats) ? COL_MUTED : COL_FAINT, right);
}

static const PanelPage *currentPage(const PanelLayout &layout, uint8_t page) {
    if (layout.count == 0 || page >= layout.count) {
        return nullptr;
    }
    return &layout.pages[page];
}

static void values(Arduino_GFX *gfx, const PanelPage &page, const Cell *cells, int count, const HostStats &stats) {
    for (int i = 0; i < count; i++) {
        metricValue(gfx, cells[i], page.widgets[cells[i].index], stats);
    }
}

void uiDraw(Arduino_GFX *gfx, const PanelLayout &layout, uint8_t page, const HostStats &stats) {
    bindTheme(layout);
    Arduino_GFX *dst = frame ? static_cast<Arduino_GFX *>(frame) : gfx;
    dst->fillScreen(COL_VOID);
    headerChrome(dst, layout, page);
    headerLive(dst, stats);
    const PanelPage *shown = currentPage(layout, page);
    if (!shown) {
        paint(dst, FONT_MD, 24, 120, COL_MUTED, "пустая панель");
        if (frame) publishFrame();
        else flushRows(0, 480);
        savedPage = 255;
        return;
    }
    Cell cells[8];
    int count = pack(*shown, cells);
    for (int i = 0; i < count; i++) {
        card(dst, cells[i]);
        const char *label = labelOf(shown->widgets[cells[i].index].kind);
        if (label[0]) paint(dst, FONT_SM, cells[i].x + 16, cells[i].y + 22, COL_FAINT, label);
    }
    values(dst, *shown, cells, count, stats);
    if (frame) publishFrame();
    else flushRows(0, 480);
    remember(page, *shown, stats);
}

void uiUpdate(Arduino_GFX *gfx, const PanelLayout &layout, uint8_t page, const HostStats &stats) {
    bindTheme(layout);
    if (!scratch) {
        headerLive(gfx, stats);
        const PanelPage *shown = currentPage(layout, page);
        if (!shown) {
            flushRows(0, 40);
            return;
        }
        Cell cells[8];
        int count = pack(*shown, cells);
        int top = 480;
        int bottom = 0;
        for (int i = 0; i < count; i++) {
            wipe(gfx, cells[i]);
            if (cells[i].y < top) top = cells[i].y;
            if (cells[i].y + cells[i].h > bottom) bottom = cells[i].y + cells[i].h;
        }
        values(gfx, *shown, cells, count, stats);
        flushRows(0, 40);
        if (bottom > top) flushRows(top, bottom - top);
        return;
    }
    compose({470, 8, 314, 26}, COL_VOID, [&](Arduino_GFX *view) { headerLive(view, stats); });
    const PanelPage *shown = currentPage(layout, page);
    if (!shown) {
        return;
    }
    if (savedPage != page) {
        return;
    }
    Cell cells[8];
    int count = pack(*shown, cells);
    for (int i = 0; i < count; i++) {
        uint8_t index = static_cast<uint8_t>(cells[i].index);
        if (index >= 6) {
            continue;
        }
        const PanelWidget &widget = shown->widgets[index];
        uint32_t sig = widgetSig(widget, stats);
        if (savedSig[index] == sig) {
            continue;
        }
        savedSig[index] = sig;
        Box box = valueBox(cells[i], widget.kind);
        compose(box, COL_PANEL, [&](Arduino_GFX *view) { metricValue(view, cells[i], widget, stats); });
    }
}
