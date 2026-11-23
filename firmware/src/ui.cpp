#include "ui.h"

#include <math.h>
#include <stdio.h>
#include <string.h>

#include "touch.h"

static constexpr uint16_t COL_VOID = RGB565(9, 9, 11);
static constexpr uint16_t COL_PANEL = RGB565(16, 16, 18);
static constexpr uint16_t COL_RAISED = RGB565(24, 24, 27);
static constexpr uint16_t COL_INK = RGB565(244, 244, 245);
static constexpr uint16_t COL_MUTED = RGB565(161, 161, 170);
static constexpr uint16_t COL_FAINT = RGB565(113, 113, 122);
static constexpr uint16_t COL_LINE = RGB565(42, 42, 46);
static constexpr uint16_t COL_SIGNAL = RGB565(213, 221, 208);

static const uint8_t *FONT_SM = u8g2_font_8x13_t_cyrillic;
static const uint8_t *FONT_MD = u8g2_font_10x20_t_cyrillic;
static const uint8_t *FONT_NUM = u8g2_font_logisoso42_tn;

static Arduino_RGB_Display *fbPanel = nullptr;

extern "C" int Cache_WriteBack_Addr(uint32_t addr, uint32_t size);

struct Cell {
    int index;
    int x;
    int y;
    int w;
    int h;
};

void uiAttach(Arduino_RGB_Display *panel) {
    fbPanel = panel;
}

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
    paint(gfx, FONT_SM, cell.x + 16, cell.y + cell.h - 16, COL_MUTED, text);
}

static void bar(Arduino_GFX *gfx, const Cell &cell, float value) {
    int x = cell.x + 16;
    int y = cell.y + cell.h - 36;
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
    int hw = 52;
    int gap = 28;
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
    int h = cell.h - 38;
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
    gfx->fillScreen(COL_VOID);
    headerChrome(gfx, layout, page);
    headerLive(gfx, stats);
    const PanelPage *shown = currentPage(layout, page);
    if (!shown) {
        paint(gfx, FONT_MD, 24, 120, COL_MUTED, "пустая панель");
        flushRows(0, 480);
        return;
    }
    Cell cells[8];
    int count = pack(*shown, cells);
    for (int i = 0; i < count; i++) {
        card(gfx, cells[i]);
        const char *label = labelOf(shown->widgets[cells[i].index].kind);
        if (label[0]) paint(gfx, FONT_SM, cells[i].x + 16, cells[i].y + 22, COL_FAINT, label);
    }
    values(gfx, *shown, cells, count, stats);
    flushRows(0, 480);
}

void uiUpdate(Arduino_GFX *gfx, const PanelLayout &layout, uint8_t page, const HostStats &stats) {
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
}
