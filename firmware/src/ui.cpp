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
/** Крупные цифры ≈ Geist Mono в превью (Inconsolata Bold) */
static const uint8_t *FONT_NUM = u8g2_font_inb53_mn;
static const uint8_t *FONT_NUM_SM = u8g2_font_inb42_mn;
/** Латиница крупно (host / ASCII) */
static const uint8_t *FONT_LAT = u8g2_font_inb42_mr;
static uint8_t FONT_KIND = 1;
static int FONT_NUM_ASCENT = 53;
static int FONT_SM_ASCENT = 42;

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
        FONT_NUM = u8g2_font_inb42_mn;
        FONT_NUM_SM = u8g2_font_inb30_mn;
        FONT_LAT = u8g2_font_inb30_mr;
        FONT_NUM_ASCENT = 42;
        FONT_SM_ASCENT = 30;
    } else if (FONT_KIND == 2) {
        FONT_SM = u8g2_font_10x20_t_cyrillic;
        FONT_MD = u8g2_font_10x20_t_cyrillic;
        FONT_NUM = u8g2_font_inb63_mn;
        FONT_NUM_SM = u8g2_font_inb49_mn;
        FONT_LAT = u8g2_font_inb49_mr;
        FONT_NUM_ASCENT = 63;
        FONT_SM_ASCENT = 49;
    } else {
        FONT_SM = u8g2_font_8x13_t_cyrillic;
        FONT_MD = u8g2_font_10x20_t_cyrillic;
        FONT_NUM = u8g2_font_inb53_mn;
        FONT_NUM_SM = u8g2_font_inb42_mn;
        FONT_LAT = u8g2_font_inb42_mr;
        FONT_NUM_ASCENT = 53;
        FONT_SM_ASCENT = 42;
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
    int gw;
    int gh;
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
        // Ширина — вся карточка: старый hw=52 не покрывал inb53/inb63,
        // при тике секунд минуты наслаивались на предыдущий кадр.
        int baseline = cell.y + cell.h / 2 + FONT_NUM_ASCENT / 3;
        int top = baseline - FONT_NUM_ASCENT - 8;
        if (top < cell.y + 26) {
            top = cell.y + 26; // ниже лейбла
        }
        int bottom = baseline + 48; // секунды на baseline+28
        if (bottom > cell.y + cell.h - 4) {
            bottom = cell.y + cell.h - 4;
        }
        return clampBox({cell.x + 8, top, cell.w - 16, bottom - top});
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
    if (scale != 1 && scale != 2 && scale != 4) {
        scale = 1;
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
    // RLE: [count:u8 1..255][color:u16 LE]… пока не наберётся dw*dh пикселей
    Serial.printf("FRAME %d %d rle\n", dw, dh);
    uint8_t run[3];
    uint16_t color = src[0];
    uint8_t count = 0;
    auto flush = [&]() {
        if (count == 0) {
            return;
        }
        run[0] = count;
        run[1] = static_cast<uint8_t>(color & 0xFF);
        run[2] = static_cast<uint8_t>(color >> 8);
        serialWriteAll(run, 3);
        count = 0;
    };
    for (int y = 0; y < dh; y++) {
        const int sy = y * scale;
        for (int x = 0; x < dw; x++) {
            const uint16_t px = src[sy * 800 + x * scale];
            if (count == 0) {
                color = px;
                count = 1;
            } else if (px == color && count < 255) {
                count++;
            } else {
                flush();
                color = px;
                count = 1;
            }
        }
        if ((y & 7) == 0) {
            delay(0);
        }
    }
    flush();
    Serial.println("ENDFRAME");
}

static void paint(Arduino_GFX *gfx, const uint8_t *font, int16_t x, int16_t baseline, uint16_t color, const char *text) {
    gfx->setFont(font);
    gfx->setTextColor(color);
    gfx->setCursor(x, baseline);
    gfx->print(text);
}

static int textWidth(Arduino_GFX *gfx, const uint8_t *font, const char *text) {
    gfx->setFont(font);
    int16_t x1 = 0;
    int16_t y1 = 0;
    uint16_t w = 0;
    uint16_t h = 0;
    gfx->getTextBounds(text, 0, 0, &x1, &y1, &w, &h);
    return static_cast<int>(w);
}

/** Крупный шрифт только если ячейка реально вмещает глиф. */
static bool useTall(const Cell &cell) {
    return cell.h >= 150 && cell.w >= 300 && cell.gw >= 2 && cell.gh >= 2;
}

/** Как Face: крупное значение сразу под лейблом карточки */
static int mainBaseline(const Cell &cell, bool tall) {
    int ascent = tall ? FONT_NUM_ASCENT : FONT_SM_ASCENT;
    int topPad = (cell.gw * cell.gh >= 2 && cell.h >= 72) ? 30 : 12;
    int baseline = cell.y + topPad + ascent;
    int floor = cell.y + cell.h - 18;
    if (baseline > floor) {
        baseline = floor;
    }
    if (baseline < cell.y + ascent + 4) {
        baseline = cell.y + ascent + 4;
    }
    return baseline;
}

static void paintMain(Arduino_GFX *gfx, const Cell &cell, const char *text, const char *unit) {
    bool tall = useTall(cell);
    const uint8_t *font = tall ? FONT_NUM : FONT_NUM_SM;
    int maxW = cell.w - 28;
    if (textWidth(gfx, font, text) > maxW && tall) {
        tall = false;
        font = FONT_NUM_SM;
    }
    // совсем узкая плитка — MD цифры не тянем, остаёмся на NUM_SM
    int baseline = mainBaseline(cell, tall);
    paint(gfx, font, cell.x + 14, baseline, COL_INK, text);
    if (unit && unit[0] && gfx->getCursorX() + 20 < cell.x + cell.w - 8) {
        int ux = gfx->getCursorX() + 4;
        paint(gfx, FONT_MD, ux, baseline, COL_FAINT, unit);
    }
}

static void paintMainLat(Arduino_GFX *gfx, const Cell &cell, const char *text) {
    bool tall = useTall(cell);
    int baseline = mainBaseline(cell, tall);
    paint(gfx, FONT_LAT, cell.x + 14, baseline, COL_INK, text);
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

static int pack(const PanelPage &page, Cell *cells, bool header) {
    if (page.count == 0) {
        return 0;
    }
    const int gap = 8;
    const int gridCols = 4;
    const int cellW = (776 - (gridCols - 1) * gap) / gridCols;
    int maxRow = 1;
    for (int i = 0; i < page.count; i++) {
        int end = page.widgets[i].row + page.widgets[i].h;
        if (end > maxRow) maxRow = end;
    }
    if (maxRow > 6) maxRow = 6;
    int budget = header ? 422 : 456;
    int unit = (budget - (maxRow - 1) * gap) / maxRow;
    if (unit < 56) unit = 56;
    int rowH[6];
    for (int r = 0; r < maxRow; r++) rowH[r] = unit;
    int used = maxRow * unit + (maxRow - 1) * gap;
    int extra = budget - used;
    if (extra > 0) {
        int cursor = 0;
        while (extra > 0) {
            rowH[cursor % maxRow]++;
            cursor++;
            extra--;
        }
    } else if (extra < 0) {
        int over = -extra;
        while (over > 0) {
            int best = 0;
            for (int r = 1; r < maxRow; r++) {
                if (rowH[r] > rowH[best]) best = r;
            }
            if (rowH[best] <= 56) break;
            rowH[best]--;
            over--;
        }
    }
    int rowY[6];
    int y = header ? 46 : 12;
    for (int r = 0; r < maxRow; r++) {
        rowY[r] = y;
        y += rowH[r] + gap;
    }
    int count = 0;
    for (int i = 0; i < page.count; i++) {
        const PanelWidget &widget = page.widgets[i];
        if (widget.row >= maxRow) continue;
        int x = 12 + widget.col * (cellW + gap);
        int top = rowY[widget.row];
        int height = 0;
        for (int r = widget.row; r < widget.row + widget.h && r < maxRow; r++) {
            height += rowH[r];
            if (r > widget.row) height += gap;
        }
        int width = widget.w * cellW + (widget.w - 1) * gap;
        cells[count++] = {i, x, top, width, height, widget.w, widget.h};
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

static void joined(char *out, size_t n, const char *a, const char *b, const char *c) {
    out[0] = 0;
    int used = 0;
    if (a && a[0]) used += snprintf(out + used, n - used, "%s", a);
    if (b && b[0]) used += snprintf(out + used, n - used, "%s%s", used ? "   " : "", b);
    if (c && c[0]) snprintf(out + used, n - used, "%s%s", used ? "   " : "", c);
    if (out[0] == 0) snprintf(out, n, "--");
}

/** Зоны карточки: скрытие снизу вверх bar → caption → meta при сжатии. */
static bool zoneBar(const Cell &cell) {
    if (cell.gw * cell.gh < 4) return false;
    return cell.h >= 100;
}

static bool zoneCaption(const Cell &cell) {
    if (cell.gw * cell.gh < 2) return false;
    return cell.h >= 88;
}

static bool zoneSplit(const Cell &cell) {
    return cell.gw >= 4 && cell.h >= 80;
}

static void caption(Arduino_GFX *gfx, const Cell &cell, const char *text) {
    if (!zoneCaption(cell)) return;
    char buf[72];
    snprintf(buf, sizeof(buf), "%s", text ? text : "");
    int maxW = cell.w - 28;
    while (buf[0] && textWidth(gfx, FONT_SM, buf) > maxW) {
        size_t n = strlen(buf);
        if (n <= 1) break;
        buf[n - 1] = 0;
    }
    // baseline выше низа, чтобы descent глифов не вылезал за карточку
    int baseline = cell.y + cell.h - 16;
    paint(gfx, FONT_SM, cell.x + 14, baseline, COL_MUTED, buf);
}

static void bar(Arduino_GFX *gfx, const Cell &cell, float value) {
    if (!zoneBar(cell)) return;
    int x = cell.x + 16;
    int y = cell.y + cell.h - 36;
    if (y < cell.y + 40) return;
    int w = cell.w - 32;
    gfx->fillRoundRect(x, y, w, 10, 5, COL_RAISED);
    if (isnan(value) || value <= 0) {
        return;
    }
    int fill = static_cast<int>(w * (value > 100 ? 100 : value) / 100.0f);
    if (fill < 6) {
        fill = 6;
    }
    gfx->fillRoundRect(x, y, fill, 10, 5, COL_SIGNAL);
}

static void paintChips(Arduino_GFX *gfx, const Cell &cell, const char *a, const char *b, const char *c) {
    if (!zoneCaption(cell) && !zoneSplit(cell)) return;
    if (zoneSplit(cell)) {
        int x = cell.x + cell.w / 2;
        int y = cell.y + 48;
        if (a && a[0]) {
            paint(gfx, FONT_SM, x, y, COL_MUTED, a);
            y += 22;
        }
        if (b && b[0]) {
            paint(gfx, FONT_SM, x, y, COL_MUTED, b);
            y += 22;
        }
        if (c && c[0]) {
            paint(gfx, FONT_SM, x, y, COL_MUTED, c);
        }
        return;
    }
    char line[72];
    joined(line, sizeof(line), a, b, c);
    if (line[0]) caption(gfx, cell, line);
}

static void bigNum(Arduino_GFX *gfx, const Cell &cell, const char *text, bool percent) {
    paintMain(gfx, cell, text, percent ? "%" : nullptr);
}

static void clockValue(Arduino_GFX *gfx, const Cell &cell, const HostStats &stats, bool seconds) {
    char hh[4] = "--";
    char mm[4] = "--";
    if (strlen(stats.clock) >= 5) {
        memcpy(hh, stats.clock, 2);
        hh[2] = 0;
        memcpy(mm, stats.clock + 3, 2);
        mm[2] = 0;
    }
    // узкая / низкая плитка — одна строка HH:MM
    if (cell.h < 110 || cell.gw < 2 || !useTall(cell)) {
        char line[12];
        snprintf(line, sizeof(line), "%s:%s", hh, mm);
        paintMain(gfx, cell, line, nullptr);
        return;
    }
    const uint8_t *font = FONT_NUM;
    int gap = FONT_KIND == 2 ? 36 : 28;
    int hw = textWidth(gfx, font, "00");
    int total = hw + gap + hw;
    if (total > cell.w - 24) {
        font = FONT_NUM_SM;
        hw = textWidth(gfx, font, "00");
        gap = 20;
        total = hw + gap + hw;
    }
    int ascent = (font == FONT_NUM) ? FONT_NUM_ASCENT : FONT_SM_ASCENT;
    int baseline = cell.y + cell.h / 2 + ascent / 3;
    if (baseline + 8 > cell.y + cell.h) {
        baseline = cell.y + cell.h - 8;
    }
    int sx = cell.x + (cell.w - total) / 2;
    if (sx < cell.x + 8) sx = cell.x + 8;
    paint(gfx, font, sx, baseline, COL_INK, hh);
    int cx = sx + hw + gap / 2;
    int mid = baseline - ascent / 2;
    int dot = FONT_KIND == 2 ? 5 : 4;
    gfx->fillCircle(cx, mid - 10, dot, COL_INK);
    gfx->fillCircle(cx, mid + 10, dot, COL_INK);
    paint(gfx, font, sx + hw + gap, baseline, COL_INK, mm);
    if (seconds && stats.sec[0] && baseline + 28 < cell.y + cell.h - 4) {
        int sw = textWidth(gfx, FONT_MD, stats.sec);
        paint(gfx, FONT_MD, cell.x + (cell.w - sw) / 2, baseline + 28, COL_MUTED, stats.sec);
    }
}

static void metricValue(Arduino_GFX *gfx, const Cell &cell, const PanelWidget &widget, const HostStats &stats) {
    bool live = linkAlive(stats);
    const WidgetOpts &opts = widget.opts;
    char num[16];
    char line[72];
    char extra[48];
    switch (widget.kind) {
    case WidgetKind::Clock:
        clockValue(gfx, cell, stats, opts.seconds);
        break;
    case WidgetKind::Date:
        paintMain(gfx, cell, stats.day[0] ? stats.day : "--", nullptr);
        if (opts.weekday) {
            show(extra, sizeof(extra), stats.wday);
            caption(gfx, cell, extra[0] ? extra : "--");
        }
        break;
    case WidgetKind::Weather:
        if (!live || isnan(stats.weatherTemp)) {
            show(line, sizeof(line), stats.weatherText);
            paint(gfx, FONT_MD, cell.x + 16, mainBaseline(cell, false), COL_INK, line[0] ? line : "нет данных");
        } else {
            snprintf(num, sizeof(num), "%.0f", stats.weatherTemp);
            paintMain(gfx, cell, num, "C");
            char place[32] = "";
            char cond[32] = "";
            char hum[24] = "";
            if (opts.place) show(place, sizeof(place), stats.weatherPlace);
            if (opts.condition) show(cond, sizeof(cond), stats.weatherText);
            if (opts.humidity && !isnan(stats.weatherHum)) snprintf(hum, sizeof(hum), "%.0f%%", stats.weatherHum);
            if (zoneSplit(cell) && !isnan(stats.weatherFeels)) {
                char feels[24];
                snprintf(feels, sizeof(feels), "ощущ. %.0f", stats.weatherFeels);
                if (!hum[0]) snprintf(hum, sizeof(hum), "%s", feels);
            }
            paintChips(gfx, cell, place, cond, hum);
        }
        break;
    case WidgetKind::Cpu:
        pct(num, sizeof(num), live ? stats.cpu : NAN);
        bigNum(gfx, cell, num, !isnan(live ? stats.cpu : NAN));
        {
            char ghz[16] = "";
            char temp[16] = "";
            char watts[16] = "";
            if (live) {
                if (opts.detail && stats.cpuMhz) snprintf(ghz, sizeof(ghz), "%.1f ГГц", stats.cpuMhz / 1000.0);
                if (opts.temp && !isnan(stats.cpuTemp)) snprintf(temp, sizeof(temp), "%.0f C", stats.cpuTemp);
                if (opts.watts && !isnan(stats.cpuWatts)) snprintf(watts, sizeof(watts), "%.0f Вт", stats.cpuWatts);
            }
            paintChips(gfx, cell, ghz, temp, watts);
        }
        break;
    case WidgetKind::Gpu:
        pct(num, sizeof(num), live ? stats.gpuLoad : NAN);
        bigNum(gfx, cell, num, live && !isnan(stats.gpuLoad));
        {
            char name[48] = "";
            char temp[16] = "";
            char watts[16] = "";
            if (live) {
                if (opts.detail) show(name, sizeof(name), stats.gpu);
                if (opts.temp && !isnan(stats.gpuTemp)) snprintf(temp, sizeof(temp), "%.0f C", stats.gpuTemp);
                if (opts.watts && !isnan(stats.gpuWatts)) snprintf(watts, sizeof(watts), "%.0f Вт", stats.gpuWatts);
            }
            paintChips(gfx, cell, name, temp, watts);
        }
        break;
    case WidgetKind::Ram:
    case WidgetKind::Vram:
    case WidgetKind::Disk: {
        uint64_t used = widget.kind == WidgetKind::Ram ? stats.memUsed : widget.kind == WidgetKind::Vram ? stats.gpuMemUsed : stats.diskUsed;
        uint64_t total = widget.kind == WidgetKind::Ram ? stats.memTotal : widget.kind == WidgetKind::Vram ? stats.gpuMemTotal : stats.diskTotal;
        float load = live ? ratio(used, total) : NAN;
        pct(num, sizeof(num), load);
        bigNum(gfx, cell, num, !isnan(load));
        if (opts.bar) bar(gfx, cell, load);
        if (opts.bytes) {
            spaceText(line, sizeof(line), used, total);
            caption(gfx, cell, line);
        }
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
        if (!live) {
            paintMain(gfx, cell, "--", nullptr);
            break;
        }
        unsigned hours = stats.uptime / 3600;
        unsigned mins = (stats.uptime % 3600) / 60;
        char hoursBuf[12];
        char minsBuf[12];
        snprintf(hoursBuf, sizeof(hoursBuf), "%u", hours);
        snprintf(minsBuf, sizeof(minsBuf), "%u", mins);
        bool tall = useTall(cell);
        const uint8_t *font = tall ? FONT_NUM : FONT_NUM_SM;
        // если не влезает в ширину — компактная одна строка меньшим шрифтом
        int baseline = mainBaseline(cell, tall);
        int need = textWidth(gfx, font, hoursBuf) + textWidth(gfx, FONT_MD, "ч") + 12 +
                   textWidth(gfx, font, minsBuf) + textWidth(gfx, FONT_MD, "м");
        if (need > cell.w - 24) {
            char line[24];
            snprintf(line, sizeof(line), "%uч %uм", hours, mins);
            paint(gfx, FONT_MD, cell.x + 14, baseline, COL_INK, line);
            break;
        }
        int x = cell.x + 14;
        paint(gfx, font, x, baseline, COL_INK, hoursBuf);
        x = gfx->getCursorX() + 2;
        paint(gfx, FONT_MD, x, baseline, COL_INK, "ч");
        x = gfx->getCursorX() + 8;
        paint(gfx, font, x, baseline, COL_INK, minsBuf);
        x = gfx->getCursorX() + 2;
        paint(gfx, FONT_MD, x, baseline, COL_INK, "м");
        break;
    }
    case WidgetKind::Host:
        show(line, sizeof(line), stats.host);
        if (!line[0]) {
            paintMain(gfx, cell, "--", nullptr);
        } else {
            // латиница крупно; иначе MD
            bool ascii = true;
            for (const char *p = line; *p; p++) {
                if (static_cast<unsigned char>(*p) > 127) {
                    ascii = false;
                    break;
                }
            }
            if (ascii) paintMainLat(gfx, cell, line);
            else paint(gfx, FONT_MD, cell.x + 16, mainBaseline(cell, cell.h >= 150), COL_INK, line);
        }
        break;
    case WidgetKind::Cursor:
        if (!live || !stats.cursorKnown) {
            paint(gfx, FONT_MD, cell.x + 16, mainBaseline(cell, false), COL_FAINT, "открой раздел Cursor");
        } else if (stats.cursorUnlimited) {
            paint(gfx, FONT_MD, cell.x + 16, mainBaseline(cell, false), COL_INK, "без лимита");
        } else {
            pct(num, sizeof(num), stats.cursorTotal);
            bigNum(gfx, cell, num, !isnan(stats.cursorTotal));
            if (opts.bar) bar(gfx, cell, stats.cursorTotal);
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
            paint(gfx, FONT_MD, cell.x + 16, mainBaseline(cell, false), COL_FAINT, "нет ключа");
        } else {
            pct(num, sizeof(num), stats.grokPercent);
            bigNum(gfx, cell, num, true);
            if (opts.bar) bar(gfx, cell, stats.grokPercent);
            if (stats.grokEnd[0] && strcmp(stats.grokEnd, "na") != 0) snprintf(line, sizeof(line), "до %s", stats.grokEnd);
            else snprintf(line, sizeof(line), "неделя");
            caption(gfx, cell, line);
        }
        break;
    case WidgetKind::Text:
        show(line, sizeof(line), widget.label);
        if (!line[0]) {
            paintMain(gfx, cell, "...", nullptr);
        } else {
            bool ascii = true;
            for (const char *p = line; *p; p++) {
                if (static_cast<unsigned char>(*p) > 127) {
                    ascii = false;
                    break;
                }
            }
            if (ascii) paintMainLat(gfx, cell, line);
            else paint(gfx, FONT_MD, cell.x + 16, mainBaseline(cell, cell.h >= 150), COL_INK, line);
        }
        break;
    case WidgetKind::Board: {
        snprintf(num, sizeof(num), "%.0f", temperatureRead());
        paintMain(gfx, cell, num, "C");
        snprintf(line, sizeof(line), "heap %u КБ   psram %u КБ", static_cast<unsigned>(ESP.getFreeHeap() / 1024), static_cast<unsigned>(ESP.getFreePsram() / 1024));
        caption(gfx, cell, line);
        break;
    }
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
    if (!layout.chrome.header) return;
    if (layout.chrome.title) {
        const char *title = page < layout.count ? layout.pages[page].title : "панель";
        paint(gfx, FONT_MD, 16, 30, COL_INK, title);
    }
    if (layout.chrome.dots) {
        int count = layout.count;
        if (count > 6) count = 6;
        for (int i = 0; i < count; i++) {
            int x = 230 + i * 22;
            if (i == page) gfx->fillRoundRect(x, 18, 16, 8, 4, COL_SIGNAL);
            else gfx->fillRoundRect(x, 20, 16, 4, 2, COL_LINE);
        }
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

void uiShowStatus(const char *title, const char *line2, const char *line3, bool ok) {
    if (!fbPanel && !frame) {
        Serial.println("status err no-dst");
        return;
    }
    // Ярко и однозначно: почти-чёрный 0x0320/0x00AB выглядел как «чёрный экран».
    const uint16_t bg = ok ? RGB565(16, 110, 56) : RGB565(24, 72, 160);
    const uint16_t accent = ok ? RGB565(120, 255, 160) : RGB565(255, 220, 80);
    const uint16_t muted = RGB565(200, 210, 230);

    // Рисуем прямо в живой FB панели (как гарантированный путь), frame — зеркало.
    Arduino_GFX *live = fbPanel ? static_cast<Arduino_GFX *>(fbPanel) : static_cast<Arduino_GFX *>(frame);
    live->fillScreen(bg);
    paint(live, FONT_MD, 40, 160, 0xFFFF, title ? title : "");
    if (line2 && line2[0]) {
        paint(live, FONT_SM, 40, 200, accent, line2);
    }
    if (line3 && line3[0]) {
        paint(live, FONT_SM, 40, 240, muted, line3);
    }
    paint(live, FONT_SM, 40, 300, muted, "Lumen panel · phase1");

    uint16_t *fb = fbPanel ? fbPanel->getFramebuffer() : nullptr;
    if (fb) {
        Cache_WriteBack_Addr(reinterpret_cast<uint32_t>(fb), 800u * 480u * 2u);
    }
    if (frame && fbPanel) {
        // держим offscreen в синхроне на случай следующего publishFrame из uiDraw
        frame->fillScreen(bg);
        paint(frame, FONT_MD, 40, 160, 0xFFFF, title ? title : "");
        if (line2 && line2[0]) paint(frame, FONT_SM, 40, 200, accent, line2);
        if (line3 && line3[0]) paint(frame, FONT_SM, 40, 240, muted, line3);
        paint(frame, FONT_SM, 40, 300, muted, "Lumen panel · phase1");
    }
    Serial.printf("status paint ok=%d bg=%04x mid=%04x\n",
                  ok ? 1 : 0,
                  bg,
                  fb ? fb[800 * 240 + 400] : 0);
}

void uiDraw(Arduino_GFX *gfx, const PanelLayout &layout, uint8_t page, const HostStats &stats) {
    bindTheme(layout);
    Arduino_GFX *dst = frame ? static_cast<Arduino_GFX *>(frame) : gfx;
    dst->fillScreen(COL_VOID);
    if (layout.chrome.header) {
        headerChrome(dst, layout, page);
        if (layout.chrome.clock) headerLive(dst, stats);
    }
    const PanelPage *shown = currentPage(layout, page);
    if (!shown) {
        paint(dst, FONT_MD, 24, 120, COL_MUTED, "пустая панель");
        if (frame) publishFrame();
        else flushRows(0, 480);
        savedPage = 255;
        return;
    }
    Cell cells[8];
    int count = pack(*shown, cells, layout.chrome.header);
    for (int i = 0; i < count; i++) {
        card(dst, cells[i]);
        const PanelWidget &item = shown->widgets[cells[i].index];
        // label скрывается на крошечных плитках (как cardZones на FE)
        if (item.opts.showLabel && cells[i].gw * cells[i].gh >= 2 && cells[i].h >= 72) {
            const char *label = labelOf(item.kind);
            if (label[0]) paint(dst, FONT_SM, cells[i].x + 16, cells[i].y + 22, COL_FAINT, label);
        }
    }
    values(dst, *shown, cells, count, stats);
    if (frame) publishFrame();
    else flushRows(0, 480);
    remember(page, *shown, stats);
}

void uiUpdate(Arduino_GFX *gfx, const PanelLayout &layout, uint8_t page, const HostStats &stats) {
    bindTheme(layout);
    if (!scratch) {
        if (layout.chrome.header && layout.chrome.clock) headerLive(gfx, stats);
        const PanelPage *shown = currentPage(layout, page);
        if (!shown) {
            if (layout.chrome.header) flushRows(0, 40);
            return;
        }
        Cell cells[8];
        int count = pack(*shown, cells, layout.chrome.header);
        int top = 480;
        int bottom = 0;
        for (int i = 0; i < count; i++) {
            wipe(gfx, cells[i]);
            if (cells[i].y < top) top = cells[i].y;
            if (cells[i].y + cells[i].h > bottom) bottom = cells[i].y + cells[i].h;
        }
        values(gfx, *shown, cells, count, stats);
        if (layout.chrome.header) flushRows(0, 40);
        if (bottom > top) flushRows(top, bottom - top);
        return;
    }
    if (layout.chrome.header && layout.chrome.clock) {
        compose({470, 8, 314, 26}, COL_VOID, [&](Arduino_GFX *view) { headerLive(view, stats); });
    }
    const PanelPage *shown = currentPage(layout, page);
    if (!shown) {
        return;
    }
    if (savedPage != page) {
        return;
    }
    Cell cells[8];
    int count = pack(*shown, cells, layout.chrome.header);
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
