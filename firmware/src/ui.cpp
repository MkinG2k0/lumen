#include "ui.h"

#include <esp_heap_caps.h>
#include <math.h>
#include <stdio.h>
#include <string.h>

#include <lvgl.h>

extern "C" {
extern const lv_font_t font_ui_16;
extern const lv_font_t font_ui_20;
extern const lv_font_t font_clock;
extern const lv_font_t font_segoe;
extern const lv_font_t font_bahn;
extern const lv_font_t font_consola_sm;
extern const lv_font_t font_segoe_sm;
extern const lv_font_t font_bahn_sm;
int Cache_WriteBack_Addr(uint32_t addr, uint32_t size);
}

struct Cell {
    int index;
    int x;
    int y;
    int w;
    int h;
    int gw;
    int gh;
};

struct CardView {
    lv_obj_t *root;
    lv_obj_t *icon;
    lv_obj_t *title;
    lv_obj_t *value;
    lv_obj_t *sub;
    lv_obj_t *arc;
    lv_obj_t *bar;
    lv_obj_t *cubes[HOST_CORES];
    lv_obj_t *hour;
    lv_obj_t *minute;
    lv_obj_t *upHours;
    lv_obj_t *upMins;
    lv_obj_t *chip[3];
    lv_obj_t *prayName;
    lv_obj_t *prayTime;
    lv_obj_t *prayMark[5];
    lv_obj_t *praySlot[5];
    lv_obj_t *devName[3];
    lv_obj_t *devPct[3];
    uint8_t cubeCount;
    uint8_t deviceRows;
    WidgetKind kind;
    uint8_t index;
    int16_t w;
    int16_t h;
    int16_t dia;
    bool showLabel;
    bool tall;
    bool donut;
    bool clockFace;
    bool split;
    uint8_t fontSize;
};

struct Palette {
    lv_color_t bg;
    lv_color_t card;
    lv_color_t raised;
    lv_color_t ink;
    lv_color_t muted;
    lv_color_t faint;
    lv_color_t line;
    lv_color_t accent;
    uint8_t font;
};

static Arduino_RGB_Display *fbPanel = nullptr;
static bool ready = false;
static bool waitingHost = false;
static Palette pal = {};
static uint8_t faceNow = 0;
static CardView cards[8] = {};
static int cardCount = 0;
static int builtCoreCount = -1;
static lv_obj_t *headerTitle = nullptr;
static lv_obj_t *headerClock = nullptr;
static lv_obj_t *dots[PANEL_MAX_PAGES] = {};

static lv_color_t from565(uint16_t color) {
    lv_color_t out;
    out.full = color;
    return out;
}

static void bindTheme(const PanelLayout &layout) {
    const PanelTheme &theme = layout.theme;
    pal.bg = from565(theme.bg);
    pal.card = from565(theme.card);
    pal.raised = from565(theme.raised);
    pal.ink = from565(theme.ink);
    pal.muted = from565(theme.muted);
    pal.faint = from565(theme.faint);
    pal.line = from565(theme.line);
    pal.accent = from565(theme.accent);
    pal.font = theme.font > 2 ? 0 : theme.font;
    faceNow = pal.font;
}

static void useFont(uint8_t cardFont) {
    faceNow = cardFont <= 2 ? cardFont : pal.font;
    if (faceNow > 2) {
        faceNow = 0;
    }
}

static const lv_font_t *bodyFont() {
    return &font_ui_16;
}

static const lv_font_t *digitLarge() {
    if (faceNow == 1) {
        return &font_segoe;
    }
    if (faceNow == 2) {
        return &font_bahn;
    }
    return &font_clock;
}

static const lv_font_t *digitSmall() {
    if (faceNow == 1) {
        return &font_segoe_sm;
    }
    if (faceNow == 2) {
        return &font_bahn_sm;
    }
    return &font_consola_sm;
}

static bool numericText(const char *text) {
    if (!text || !text[0]) {
        return false;
    }
    bool digit = false;
    for (const auto *p = reinterpret_cast<const unsigned char *>(text); *p; p++) {
        if (*p == ' ' || *p == '.' || *p == '%' || *p == '-') {
            continue;
        }
        if (*p < '0' || *p > '9') {
            return false;
        }
        digit = true;
    }
    return digit || text[0] == '-';
}

static bool preferLargeDigits(const CardView &card) {
    if (card.fontSize > 0) {
        return card.fontSize >= 40;
    }
    return card.tall || card.h >= 160;
}

static const lv_font_t *heroFont(const CardView &card, const char *text) {
    if (numericText(text)) {
        return preferLargeDigits(card) ? digitLarge() : digitSmall();
    }
    if (card.tall || card.h >= 96) {
        return &lv_font_montserrat_40;
    }
    return &lv_font_montserrat_28;
}

static bool asciiOnly(const char *text) {
    if (!text) {
        return true;
    }
    for (const auto *p = reinterpret_cast<const unsigned char *>(text); *p; p++) {
        if (*p < 32 || *p > 126) {
            return false;
        }
    }
    return true;
}

static bool startsWith(const char *text, const char *prefix) {
    if (!text) {
        return false;
    }
    for (size_t i = 0; prefix[i]; i++) {
        if (text[i] != prefix[i]) {
            return false;
        }
    }
    return true;
}

static const char *gpuModel(const char *name) {
    if (startsWith(name, "NVIDIA GeForce ")) {
        return name + 15;
    }
    if (startsWith(name, "NVIDIA_GeForce_")) {
        return name + 15;
    }
    return name ? name : "";
}

static void show(char *out, size_t n, const char *src) {
    snprintf(out, n, "%s", src ? src : "");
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
    if (isnan(value)) {
        snprintf(out, n, "--");
    } else {
        snprintf(out, n, "%.0f%%", value);
    }
}

static int clampPct(float value) {
    if (isnan(value) || value <= 0) {
        return 0;
    }
    if (value > 100) {
        return 100;
    }
    return static_cast<int>(lroundf(value));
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

static void joined(char *out, size_t n, const char *a, const char *b, const char *c) {
    out[0] = 0;
    int used = 0;
    if (a && a[0]) {
        used += snprintf(out + used, n - static_cast<size_t>(used), "%s", a);
    }
    if (b && b[0]) {
        used += snprintf(out + used, n - static_cast<size_t>(used), "%s%s", used ? "   " : "", b);
    }
    if (c && c[0]) {
        snprintf(out + used, n - static_cast<size_t>(used), "%s%s", used ? "   " : "", c);
    }
}

static void plain(lv_obj_t *obj) {
    lv_obj_set_style_pad_all(obj, 0, 0);
    lv_obj_set_style_border_width(obj, 0, 0);
    lv_obj_set_style_shadow_width(obj, 0, 0);
    lv_obj_set_style_outline_width(obj, 0, 0);
    lv_obj_clear_flag(obj, LV_OBJ_FLAG_SCROLLABLE);
    lv_obj_clear_flag(obj, LV_OBJ_FLAG_CLICKABLE);
}

static lv_obj_t *addLabel(lv_obj_t *parent, const lv_font_t *font, lv_color_t color) {
    lv_obj_t *label = lv_label_create(parent);
    plain(label);
    lv_obj_set_style_text_font(label, font, 0);
    lv_obj_set_style_text_color(label, color, 0);
    lv_label_set_long_mode(label, LV_LABEL_LONG_DOT);
    return label;
}

static void showObj(lv_obj_t *obj, bool on) {
    if (!obj) {
        return;
    }
    if (on) {
        lv_obj_clear_flag(obj, LV_OBJ_FLAG_HIDDEN);
    } else {
        lv_obj_add_flag(obj, LV_OBJ_FLAG_HIDDEN);
    }
}

static const char *labelOf(WidgetKind kind) {
    switch (kind) {
    case WidgetKind::Clock: return "время";
    case WidgetKind::Date: return "дата";
    case WidgetKind::Weather: return "погода";
    case WidgetKind::Prayer: return "намаз";
    case WidgetKind::Print: return "печать";
    case WidgetKind::Devices: return "устройства";
    case WidgetKind::Top: return "топ процесс";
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

static const char *iconOf(WidgetKind kind) {
    switch (kind) {
    case WidgetKind::Clock: return LV_SYMBOL_LOOP;
    case WidgetKind::Date: return LV_SYMBOL_FILE;
    case WidgetKind::Weather: return LV_SYMBOL_TINT;
    case WidgetKind::Prayer: return LV_SYMBOL_BELL;
    case WidgetKind::Print: return LV_SYMBOL_DOWNLOAD;
    case WidgetKind::Devices: return LV_SYMBOL_USB;
    case WidgetKind::Top: return LV_SYMBOL_BARS;
    case WidgetKind::Cpu: return LV_SYMBOL_SETTINGS;
    case WidgetKind::Gpu: return LV_SYMBOL_IMAGE;
    case WidgetKind::Ram: return LV_SYMBOL_SD_CARD;
    case WidgetKind::Vram: return LV_SYMBOL_USB;
    case WidgetKind::Disk: return LV_SYMBOL_DRIVE;
    case WidgetKind::Cores: return LV_SYMBOL_BARS;
    case WidgetKind::Uptime: return LV_SYMBOL_POWER;
    case WidgetKind::Host: return LV_SYMBOL_HOME;
    case WidgetKind::Cursor: return LV_SYMBOL_EDIT;
    case WidgetKind::Grok: return LV_SYMBOL_CHARGE;
    case WidgetKind::Text: return LV_SYMBOL_FILE;
    case WidgetKind::Board: return LV_SYMBOL_USB;
    }
    return LV_SYMBOL_DUMMY;
}

static bool percentKind(WidgetKind kind) {
    return kind == WidgetKind::Cpu || kind == WidgetKind::Gpu || kind == WidgetKind::Ram ||
           kind == WidgetKind::Vram || kind == WidgetKind::Disk || kind == WidgetKind::Grok ||
           kind == WidgetKind::Print || kind == WidgetKind::Top || kind == WidgetKind::Cursor;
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
        if (end > maxRow) {
            maxRow = end;
        }
    }
    if (maxRow > 6) {
        maxRow = 6;
    }
    int budget = header ? 422 : 456;
    int unit = (budget - (maxRow - 1) * gap) / maxRow;
    if (unit < 56) {
        unit = 56;
    }
    int rowH[6];
    for (int r = 0; r < maxRow; r++) {
        rowH[r] = unit;
    }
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
                if (rowH[r] > rowH[best]) {
                    best = r;
                }
            }
            if (rowH[best] <= 56) {
                break;
            }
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
    for (int i = 0; i < page.count && count < 8; i++) {
        const PanelWidget &widget = page.widgets[i];
        if (widget.row >= maxRow) {
            continue;
        }
        int x = 12 + widget.col * (cellW + gap);
        int top = rowY[widget.row];
        int height = 0;
        for (int r = widget.row; r < widget.row + widget.h && r < maxRow; r++) {
            height += rowH[r];
            if (r > widget.row) {
                height += gap;
            }
        }
        int width = widget.w * cellW + (widget.w > 0 ? widget.w - 1 : 0) * gap;
        cells[count++] = {i, x, top, width, height, widget.w, widget.h};
    }
    return count;
}

static void dropWidgets() {
    cardCount = 0;
    builtCoreCount = -1;
    headerTitle = nullptr;
    headerClock = nullptr;
    for (lv_obj_t *&dot : dots) {
        dot = nullptr;
    }
    memset(cards, 0, sizeof(cards));
}

/** Одна карточка «откройте Lumen», пока нет STAT с хоста. */
static void drawWaitHost() {
    waitingHost = true;
    lv_obj_t *screen = lv_scr_act();
    lv_obj_clean(screen);
    dropWidgets();
    plain(screen);
    lv_obj_set_style_bg_color(screen, pal.bg, 0);
    lv_obj_set_style_bg_opa(screen, LV_OPA_COVER, 0);

    constexpr int cardW = 440;
    constexpr int cardH = 168;
    lv_obj_t *root = lv_obj_create(screen);
    plain(root);
    lv_obj_set_size(root, cardW, cardH);
    lv_obj_align(root, LV_ALIGN_CENTER, 0, 0);
    lv_obj_set_style_radius(root, 16, 0);
    lv_obj_set_style_bg_color(root, pal.card, 0);
    lv_obj_set_style_bg_opa(root, LV_OPA_COVER, 0);
    lv_obj_set_style_border_color(root, pal.line, 0);
    lv_obj_set_style_border_width(root, 1, 0);

    lv_obj_t *tag = addLabel(root, bodyFont(), pal.faint);
    lv_label_set_text(tag, "плата");
    lv_obj_align(tag, LV_ALIGN_TOP_LEFT, 20, 18);

    lv_obj_t *title = addLabel(root, &font_ui_20, pal.ink);
    lv_label_set_long_mode(title, LV_LABEL_LONG_WRAP);
    lv_obj_set_width(title, cardW - 40);
    lv_label_set_text(title, "подключите Lumen");
    lv_obj_align(title, LV_ALIGN_TOP_LEFT, 20, 52);

    lv_obj_t *hint = addLabel(root, bodyFont(), pal.muted);
    lv_label_set_long_mode(hint, LV_LABEL_LONG_WRAP);
    lv_obj_set_width(hint, cardW - 40);
    lv_label_set_text(hint, "откройте приложение на ПК");
    lv_obj_align(hint, LV_ALIGN_TOP_LEFT, 20, 100);
}

static void placeValue(CardView &card) {
    if (!card.value || card.clockFace || card.upHours) {
        return;
    }
    if (card.split) {
        lv_obj_set_width(card.value, LV_SIZE_CONTENT);
        lv_obj_set_style_text_align(card.value, LV_TEXT_ALIGN_LEFT, 0);
        return;
    }
    int right = card.donut ? card.dia + 22 : 14;
    lv_obj_set_width(card.value, card.w - 14 - right);
    lv_obj_set_style_text_align(card.value, LV_TEXT_ALIGN_LEFT, 0);
    lv_obj_align(card.value, LV_ALIGN_TOP_LEFT, 14, card.showLabel ? 40 : 14);
}

static const char *prayerName(int index) {
    static const char *names[] = {"фаджр", "зухр", "аср", "магриб", "иша"};
    if (index < 0 || index > 4) {
        return "--";
    }
    return names[index];
}

static int prayerMinutes(const char *text) {
    if (!text || text[2] != ':' || text[0] < '0' || text[1] < '0' || text[3] < '0' || text[4] < '0') {
        return -1;
    }
    int hour = (text[0] - '0') * 10 + (text[1] - '0');
    int minute = (text[3] - '0') * 10 + (text[4] - '0');
    if (hour > 23 || minute > 59) {
        return -1;
    }
    return hour * 60 + minute;
}

static int parsePrayer(const char *src, char out[5][6]) {
    memset(out, 0, 5 * 6);
    if (!src || !src[0] || strcmp(src, "na") == 0) {
        return 0;
    }
    int count = 0;
    const char *cursor = src;
    while (count < 5 && *cursor) {
        int used = 0;
        while (*cursor && *cursor != ',' && used < 5) {
            out[count][used++] = *cursor++;
        }
        out[count][used] = 0;
        if (*cursor == ',') {
            cursor++;
        }
        count++;
    }
    return count;
}

static int nextPrayer(const char times[5][6], const char *clock) {
    int now = prayerMinutes(clock);
    if (now < 0) {
        return 0;
    }
    for (int i = 0; i < 5; i++) {
        int at = prayerMinutes(times[i]);
        if (at >= 0 && at > now) {
            return i;
        }
    }
    return 0;
}

static void setMain(CardView &card, const char *text, bool preferBig) {
    const char *shown = text && text[0] ? text : "--";
    bool big = preferBig && asciiOnly(shown);
    showObj(card.value, true);
    lv_obj_set_style_text_font(card.value, big ? heroFont(card, shown) : bodyFont(), 0);
    lv_label_set_text(card.value, shown);
    placeValue(card);
}

static void setSub(CardView &card, const char *text) {
    if (!card.sub) {
        return;
    }
    if (!text || !text[0]) {
        lv_label_set_text(card.sub, "");
        showObj(card.sub, false);
        return;
    }
    lv_label_set_text(card.sub, text);
    showObj(card.sub, true);
}

static void setMeter(CardView &card, float value, bool on) {
    showObj(card.arc, on && card.donut);
    showObj(card.bar, on && card.bar != nullptr);
    int shown = on ? clampPct(value) : 0;
    if (card.arc) {
        lv_arc_set_value(card.arc, shown);
    }
    if (card.bar && !card.donut) {
        lv_bar_set_value(card.bar, shown, LV_ANIM_OFF);
    }
}

static void paintCard(CardView &card, const PanelWidget &widget, const HostStats &stats) {
    useFont(widget.opts.font);
    if (card.title) {
        lv_obj_set_style_text_font(card.title, bodyFont(), 0);
    }
    if (card.sub && !card.clockFace) {
        lv_obj_set_style_text_font(card.sub, bodyFont(), 0);
    }
    bool live = linkAlive(stats);
    const WidgetOpts &opts = widget.opts;
    char num[32];
    char sub[96];
    char a[40];
    char b[40];
    char c[40];
    sub[0] = 0;
    num[0] = 0;

    switch (widget.kind) {
    case WidgetKind::Clock:
        setMeter(card, NAN, false);
        if (card.clockFace && card.hour && card.minute) {
            char hh[4] = "--";
            char mm[4] = "--";
            if (stats.clock[2] == ':' && stats.clock[0] && stats.clock[3]) {
                hh[0] = stats.clock[0];
                hh[1] = stats.clock[1];
                hh[2] = 0;
                mm[0] = stats.clock[3];
                mm[1] = stats.clock[4];
                mm[2] = 0;
            }
            lv_label_set_text(card.hour, hh);
            lv_label_set_text(card.minute, mm);
            showObj(card.value, false);
            if (card.sub) {
                if (opts.seconds && stats.sec[0]) {
                    lv_label_set_text(card.sub, stats.sec);
                    showObj(card.sub, true);
                } else if (opts.seconds) {
                    lv_label_set_text(card.sub, "--");
                    showObj(card.sub, true);
                } else {
                    showObj(card.sub, false);
                }
            }
            break;
        }
        show(num, sizeof(num), stats.clock);
        if (!num[0]) {
            snprintf(num, sizeof(num), "--");
        }
        setMain(card, num, true);
        if (opts.seconds) {
            show(sub, sizeof(sub), stats.sec);
        }
        setSub(card, sub);
        break;
    case WidgetKind::Date:
        show(num, sizeof(num), stats.day);
        setMeter(card, NAN, false);
        setMain(card, num[0] ? num : "--", true);
        if (opts.weekday) {
            show(sub, sizeof(sub), stats.wday);
        }
        setSub(card, sub);
        break;
    case WidgetKind::Weather: {
        setMeter(card, NAN, false);
        if (!live || isnan(stats.weatherTemp)) {
            for (lv_obj_t *label : card.chip) {
                if (label) {
                    showObj(lv_obj_get_parent(label), false);
                }
            }
            show(num, sizeof(num), stats.weatherText);
            setMain(card, num[0] ? num : "нет данных", false);
            setSub(card, "");
            break;
        }
        snprintf(num, sizeof(num), card.split ? "%.0f" : "%.0f C", stats.weatherTemp);
        setMain(card, num, true);
        char lines[6][28];
        int lineCount = 0;
        if (opts.place) {
            show(a, sizeof(a), stats.weatherPlace);
            if (a[0] && lineCount < 6) {
                snprintf(lines[lineCount++], sizeof(lines[0]), "%s", a);
            }
        }
        if (opts.condition) {
            show(b, sizeof(b), stats.weatherText);
            if (b[0] && lineCount < 6) {
                snprintf(lines[lineCount++], sizeof(lines[0]), "%s", b);
            }
        }
        if (opts.humidity && !isnan(stats.weatherHum) && lineCount < 6) {
            snprintf(lines[lineCount++], sizeof(lines[0]), "%.0f%%", stats.weatherHum);
        }
        if (opts.feels && !isnan(stats.weatherFeels) && lineCount < 6) {
            snprintf(lines[lineCount++], sizeof(lines[0]), "ощущ. %.0f", stats.weatherFeels);
        }
        if (opts.wind && !isnan(stats.weatherWind) && lineCount < 6) {
            snprintf(lines[lineCount++], sizeof(lines[0]), "%.0f м/с", stats.weatherWind);
        }
        if (opts.uv && !isnan(stats.weatherUv) && lineCount < 6) {
            snprintf(lines[lineCount++], sizeof(lines[0]), "UV %.0f", stats.weatherUv);
        }
        if (card.split && card.chip[0]) {
            for (int i = 0; i < 3; i++) {
                lv_obj_t *label = card.chip[i];
                if (!label) {
                    continue;
                }
                bool on = i < lineCount && lines[i][0];
                lv_label_set_text(label, on ? lines[i] : "");
                showObj(lv_obj_get_parent(label), on);
            }
            setSub(card, "");
            break;
        }
        sub[0] = 0;
        for (int i = 0; i < lineCount && i < 3; i++) {
            size_t used = strlen(sub);
            if (used && used + 2 < sizeof(sub)) {
                sub[used] = ' ';
                sub[used + 1] = ' ';
                sub[used + 2] = 0;
            }
            snprintf(sub + strlen(sub), sizeof(sub) - strlen(sub), "%s", lines[i]);
        }
        setSub(card, sub);
        break;
    }
    case WidgetKind::Cpu:
        pct(num, sizeof(num), live ? stats.cpu : NAN);
        setMeter(card, live ? stats.cpu : NAN, live && !isnan(stats.cpu));
        setMain(card, num, true);
        a[0] = b[0] = c[0] = 0;
        if (live) {
            if (opts.detail && stats.cpuMhz) {
                snprintf(a, sizeof(a), "%.1f ГГц", stats.cpuMhz / 1000.0);
            }
            if (opts.temp && !isnan(stats.cpuTemp)) {
                snprintf(b, sizeof(b), "%.0f C", stats.cpuTemp);
            }
            if (opts.watts && !isnan(stats.cpuWatts)) {
                snprintf(c, sizeof(c), "%.0f Вт", stats.cpuWatts);
            }
        }
        joined(sub, sizeof(sub), a, b, c);
        setSub(card, sub);
        break;
    case WidgetKind::Gpu:
        pct(num, sizeof(num), live ? stats.gpuLoad : NAN);
        setMeter(card, live ? stats.gpuLoad : NAN, live && !isnan(stats.gpuLoad));
        setMain(card, num, true);
        a[0] = b[0] = c[0] = 0;
        if (live) {
            if (opts.detail) {
                show(a, sizeof(a), gpuModel(stats.gpu));
            }
            if (opts.temp && !isnan(stats.gpuTemp)) {
                snprintf(b, sizeof(b), "%.0f C", stats.gpuTemp);
            }
            if (opts.watts && !isnan(stats.gpuWatts)) {
                snprintf(c, sizeof(c), "%.0f Вт", stats.gpuWatts);
            }
        }
        joined(sub, sizeof(sub), a, b, c);
        setSub(card, sub);
        break;
    case WidgetKind::Ram:
    case WidgetKind::Vram:
    case WidgetKind::Disk: {
        uint64_t used = widget.kind == WidgetKind::Ram ? stats.memUsed
                        : widget.kind == WidgetKind::Vram ? stats.gpuMemUsed
                                                          : stats.diskUsed;
        uint64_t total = widget.kind == WidgetKind::Ram ? stats.memTotal
                         : widget.kind == WidgetKind::Vram ? stats.gpuMemTotal
                                                           : stats.diskTotal;
        float load = live ? ratio(used, total) : NAN;
        pct(num, sizeof(num), load);
        setMeter(card, load, !isnan(load));
        setMain(card, num, true);
        if (opts.bytes && live) {
            spaceText(sub, sizeof(sub), used, total);
        }
        setSub(card, sub);
        break;
    }
    case WidgetKind::Cores: {
        setMeter(card, NAN, false);
        setSub(card, "");
        if (card.cubeCount == 0) {
            setMain(card, "нет данных", false);
            break;
        }
        showObj(card.value, false);
        int count = live ? stats.coreCount : 0;
        if (count > card.cubeCount) {
            count = card.cubeCount;
        }
        bool split = opts.pe;
        bool hasP = false;
        bool hasE = false;
        if (split) {
            for (int i = 0; i < count; i++) {
                hasP = hasP || stats.coreKind[i] == 1;
                hasE = hasE || stats.coreKind[i] == 2;
            }
            split = hasP && hasE;
        }
        lv_color_t eCore = lv_color_make(110, 154, 224);
        for (int i = 0; i < card.cubeCount; i++) {
            int pct = i < count ? clampPct(stats.cores[i]) : 0;
            lv_color_t hue = pal.accent;
            if (split && i < count && stats.coreKind[i] == 2) {
                hue = eCore;
            }
            int floor = split ? 48 : 0;
            int shown = floor + pct * (255 - floor) / 100;
            lv_obj_set_style_bg_color(card.cubes[i], lv_color_mix(hue, pal.raised, static_cast<lv_opa_t>(shown)), 0);
        }
        break;
    }
    case WidgetKind::Prayer: {
        setMeter(card, NAN, false);
        char times[5][6];
        int count = parsePrayer(stats.prayer, times);
        bool ready = count == 5 && prayerMinutes(times[0]) >= 0;
        int next = ready ? nextPrayer(times, stats.clock) : -1;
        if (card.praySlot[0]) {
            if (card.prayName) {
                lv_label_set_text(card.prayName, next >= 0 ? prayerName(next) : "--");
            }
            if (card.prayTime) {
                lv_label_set_text(card.prayTime, next >= 0 ? times[next] : "--");
            }
            for (int i = 0; i < 5; i++) {
                lv_label_set_text(card.prayMark[i], prayerName(i));
                lv_label_set_text(card.praySlot[i], ready ? times[i] : "--");
                bool on = i == next;
                lv_color_t ink = on ? pal.accent : pal.muted;
                lv_obj_set_style_text_color(card.prayMark[i], ink, 0);
                lv_obj_set_style_text_color(card.praySlot[i], on ? pal.accent : pal.ink, 0);
                lv_obj_t *box = lv_obj_get_parent(card.prayMark[i]);
                if (box) {
                    lv_obj_set_style_bg_color(box, on ? pal.accent : pal.raised, 0);
                    lv_obj_set_style_bg_opa(box, on ? LV_OPA_30 : LV_OPA_TRANSP, 0);
                }
            }
            showObj(card.value, false);
            setSub(card, "");
            break;
        }
        setMain(card, next >= 0 ? times[next] : "--", true);
        setSub(card, next >= 0 ? prayerName(next) : "");
        break;
    }
    case WidgetKind::Uptime:
        setMeter(card, NAN, false);
        if (!live) {
            if (card.upHours && card.upMins) {
                lv_label_set_text(card.upHours, "--");
                lv_label_set_text(card.upMins, "");
                showObj(card.value, false);
                setSub(card, "");
                break;
            }
            setMain(card, "--", true);
            setSub(card, "");
            break;
        }
        if (card.upHours && card.upMins) {
            snprintf(a, sizeof(a), "%u", stats.uptime / 3600);
            snprintf(b, sizeof(b), "%u", (stats.uptime % 3600) / 60);
            lv_label_set_text(card.upHours, a);
            lv_label_set_text(card.upMins, b);
            showObj(card.value, false);
            setSub(card, "");
            break;
        }
        snprintf(num, sizeof(num), "%uч %uм", stats.uptime / 3600, (stats.uptime % 3600) / 60);
        setMain(card, num, false);
        setSub(card, "");
        break;
    case WidgetKind::Host:
        setMeter(card, NAN, false);
        show(num, sizeof(num), stats.host);
        setMain(card, num[0] ? num : "--", true);
        setSub(card, "");
        break;
    case WidgetKind::Cursor:
        if (!live || !stats.cursorKnown) {
            setMeter(card, NAN, false);
            setMain(card, "открой раздел Cursor", false);
            setSub(card, "");
            break;
        }
        if (stats.cursorUnlimited) {
            setMeter(card, NAN, false);
            setMain(card, "без лимита", false);
            setSub(card, "");
            break;
        }
        pct(num, sizeof(num), stats.cursorTotal);
        setMeter(card, stats.cursorTotal, !isnan(stats.cursorTotal));
        setMain(card, num, true);
        a[0] = b[0] = c[0] = 0;
        if (!isnan(stats.cursorAuto)) {
            snprintf(a, sizeof(a), "Auto %.0f", stats.cursorAuto);
        }
        if (!isnan(stats.cursorApi)) {
            snprintf(b, sizeof(b), "API %.0f", stats.cursorApi);
        }
        if (stats.cursorEnd[0] && strcmp(stats.cursorEnd, "na") != 0) {
            snprintf(c, sizeof(c), "до %s", stats.cursorEnd);
        }
        joined(sub, sizeof(sub), a, b, c);
        setSub(card, sub);
        break;
    case WidgetKind::Print: {
        bool off = !stats.printState[0] || strcmp(stats.printState, "na") == 0 || strcmp(stats.printState, "off") == 0;
        bool idle = strcmp(stats.printState, "idle") == 0;
        bool fail = strcmp(stats.printState, "fail") == 0;
        char temps[24] = "";
        if (!isnan(stats.printNozzle) || !isnan(stats.printBed)) {
            if (!isnan(stats.printNozzle) && !isnan(stats.printBed)) {
                snprintf(temps, sizeof(temps), "%.0f°/%.0f°", stats.printNozzle, stats.printBed);
            } else if (!isnan(stats.printNozzle)) {
                snprintf(temps, sizeof(temps), "%.0f°/—", stats.printNozzle);
            } else {
                snprintf(temps, sizeof(temps), "—/%.0f°", stats.printBed);
            }
        }
        const char *err = (stats.printError || fail) ? "Ошибки" : "";
        if (!live || off) {
            setMeter(card, NAN, false);
            setMain(card, "нет принтера", false);
            setSub(card, "");
            break;
        }
        if (idle) {
            setMeter(card, 0, false);
            setMain(card, "принтер в сети", false);
            joined(sub, sizeof(sub), temps[0] ? temps : "нет печати", err, "");
            setSub(card, sub);
            break;
        }
        setMeter(card, stats.printPct, !isnan(stats.printPct));
        pct(num, sizeof(num), stats.printPct);
        setMain(card, num, true);
        char name[48];
        show(name, sizeof(name), stats.printName);
        char left[24] = "";
        if (stats.printLeft > 0) {
            int hours = stats.printLeft / 60;
            int mins = stats.printLeft % 60;
            if (hours > 0) {
                snprintf(left, sizeof(left), "%dч %dм", hours, mins);
            } else {
                snprintf(left, sizeof(left), "%dм", mins);
            }
        }
        const char *mark = "";
        if (err[0]) mark = err;
        else if (strcmp(stats.printState, "pause") == 0) mark = "пауза";
        else if (strcmp(stats.printState, "done") == 0) mark = "готово";
        else if (strcmp(stats.printState, "prep") == 0) mark = "готовится";
        char mid[40] = "";
        if (left[0] && temps[0]) {
            snprintf(mid, sizeof(mid), "%s  %s", left, temps);
        } else if (left[0]) {
            snprintf(mid, sizeof(mid), "%s", left);
        } else {
            snprintf(mid, sizeof(mid), "%s", temps);
        }
        joined(sub, sizeof(sub), name, mid, mark);
        setSub(card, sub);
        break;
    }
    case WidgetKind::Grok:
        if (!live || isnan(stats.grokPercent)) {
            setMeter(card, NAN, false);
            setMain(card, "нет ключа", false);
            setSub(card, "");
            break;
        }
        pct(num, sizeof(num), stats.grokPercent);
        setMeter(card, stats.grokPercent, true);
        setMain(card, num, true);
        if (stats.grokEnd[0] && strcmp(stats.grokEnd, "na") != 0) {
            snprintf(sub, sizeof(sub), "до %s", stats.grokEnd);
        } else {
            snprintf(sub, sizeof(sub), "неделя");
        }
        setSub(card, sub);
        break;
    case WidgetKind::Text:
        setMeter(card, NAN, false);
        show(num, sizeof(num), widget.label);
        setMain(card, num[0] ? num : "...", true);
        setSub(card, "");
        break;
    case WidgetKind::Board:
        setMeter(card, NAN, false);
        snprintf(num, sizeof(num), "%.0f C", temperatureRead());
        setMain(card, num, true);
        snprintf(sub, sizeof(sub), "heap %u КБ   psram %u КБ",
                 static_cast<unsigned>(ESP.getFreeHeap() / 1024),
                 static_cast<unsigned>(ESP.getFreePsram() / 1024));
        setSub(card, sub);
        break;
    case WidgetKind::Top:
        if (!live || !stats.topName[0] || strcmp(stats.topName, "na") == 0 || isnan(stats.topCpu)) {
            setMeter(card, 0, false);
            setMain(card, "--", true);
            setSub(card, "тихо");
            break;
        }
        pct(num, sizeof(num), stats.topCpu);
        setMeter(card, stats.topCpu, true);
        setMain(card, num, true);
        show(a, sizeof(a), stats.topName);
        b[0] = 0;
        if (opts.detail && stats.gpuTopName[0] && strcmp(stats.gpuTopName, "na") != 0 && !isnan(stats.gpuTop)) {
            snprintf(b, sizeof(b), "GPU %.0f", stats.gpuTop);
        }
        joined(sub, sizeof(sub), a, b, "");
        setSub(card, sub);
        break;
    case WidgetKind::Devices: {
        setMeter(card, NAN, false);
        showObj(card.value, false);
        showObj(card.sub, false);
        char raw[96];
        show(raw, sizeof(raw), stats.devices);
        bool empty = !live || !raw[0] || strcmp(raw, "na") == 0;
        for (uint8_t i = 0; i < 3; i++) {
            if (!card.devName[i] || !card.devPct[i]) {
                continue;
            }
            bool on = !empty && i < card.deviceRows;
            showObj(lv_obj_get_parent(card.devName[i]), on);
            if (!on) {
                continue;
            }
            char slot[40] = "";
            uint8_t at = 0;
            const char *cursor = raw;
            while (*cursor && at < i) {
                if (*cursor == ',') {
                    at += 1;
                }
                cursor += 1;
            }
            if (at == i && *cursor) {
                size_t n = 0;
                while (cursor[n] && cursor[n] != ',' && n + 1 < sizeof(slot)) {
                    slot[n] = cursor[n];
                    n += 1;
                }
                slot[n] = 0;
            }
            char *sep = strchr(slot, ':');
            if (!sep) {
                lv_label_set_text(card.devName[i], slot[0] ? slot : "--");
                lv_label_set_text(card.devPct[i], "—");
                continue;
            }
            *sep = 0;
            char *body = sep + 1;
            size_t bodyLen = strlen(body);
            if (bodyLen && (body[bodyLen - 1] == '+' || body[bodyLen - 1] == '!')) {
                body[bodyLen - 1] = 0;
            }
            lv_label_set_text(card.devName[i], slot[0] ? slot : "--");
            lv_label_set_text(card.devPct[i], body[0] ? body : "—");
        }
        if (empty && card.devName[0]) {
            showObj(lv_obj_get_parent(card.devName[0]), true);
            lv_label_set_text(card.devName[0], "нет устройств");
            lv_label_set_text(card.devPct[0], "");
            for (uint8_t i = 1; i < 3; i++) {
                if (card.devName[i]) {
                    showObj(lv_obj_get_parent(card.devName[i]), false);
                }
            }
        }
        break;
    }
    }
}

static void headerText(char *out, size_t n, const HostStats &stats) {
    if (!linkAlive(stats)) {
        snprintf(out, n, "нет связи");
        return;
    }
    if (stats.sec[0]) {
        snprintf(out, n, "%s  %s:%s", stats.day, stats.clock, stats.sec);
        return;
    }
    snprintf(out, n, "%s  %s", stats.day, stats.clock);
}

static int coresOnPage(const PanelPage *page, const HostStats &stats) {
    if (!page) {
        return -1;
    }
    bool has = false;
    for (uint8_t i = 0; i < page->count; i++) {
        if (page->widgets[i].kind == WidgetKind::Cores) {
            has = true;
        }
    }
    if (!has) {
        return -1;
    }
    if (!linkAlive(stats) || stats.coreCount <= 0) {
        return 0;
    }
    int count = stats.coreCount;
    if (count > HOST_CORES) {
        count = HOST_CORES;
    }
    return count;
}

static int coreCols(int count) {
    if (count <= 4) {
        return count < 1 ? 1 : count;
    }
    if (count <= 8) {
        return 4;
    }
    if (count <= 12) {
        return 6;
    }
    return 8;
}

static void makeCubes(CardView &card, int count) {
    if (count < 1) {
        return;
    }
    if (count > HOST_CORES) {
        count = HOST_CORES;
    }
    int cols = coreCols(count);
    int rows = (count + cols - 1) / cols;
    int gap = 6;
    int inset = 14;
    int top = card.showLabel ? 40 : inset;
    int availW = card.w - inset * 2;
    int availH = card.h - top - inset;
    if (availW < cols || availH < rows) {
        return;
    }
    int side = (availW - (cols - 1) * gap) / cols;
    int sideH = (availH - (rows - 1) * gap) / rows;
    if (sideH < side) {
        side = sideH;
    }
    if (side < 8) {
        side = 8;
    }
    int gridW = cols * side + (cols - 1) * gap;
    int gridH = rows * side + (rows - 1) * gap;
    int originX = inset + (availW - gridW) / 2;
    // С хедером — сетка в оставшемся поле; без — сверху с тем же inset, что по бокам
    int originY = card.showLabel ? top + (availH - gridH) / 2 : top;
    int radius = side >= 18 ? 5 : 3;
    for (int i = 0; i < count; i++) {
        int col = i % cols;
        int row = i / cols;
        lv_obj_t *cube = lv_obj_create(card.root);
        plain(cube);
        lv_obj_set_size(cube, side, side);
        lv_obj_set_pos(cube, originX + col * (side + gap), originY + row * (side + gap));
        lv_obj_set_style_radius(cube, radius, 0);
        lv_obj_set_style_bg_color(cube, pal.raised, 0);
        lv_obj_set_style_bg_opa(cube, LV_OPA_COVER, 0);
        lv_obj_set_style_border_color(cube, pal.line, 0);
        lv_obj_set_style_border_width(cube, 1, 0);
        card.cubes[i] = cube;
    }
    card.cubeCount = static_cast<uint8_t>(count);
}

static void makeCard(CardView &card, const Cell &cell, const PanelWidget &widget, const HostStats &stats) {
    useFont(widget.opts.font);
    bool showLabel = widget.opts.showLabel && cell.gw * cell.gh >= 2 && cell.h >= 72;
    card.kind = widget.kind;
    card.index = static_cast<uint8_t>(cell.index);
    card.w = static_cast<int16_t>(cell.w);
    card.h = static_cast<int16_t>(cell.h);
    card.showLabel = showLabel;
    card.tall = cell.h >= 150 && cell.w >= 280 && cell.gw >= 2 && cell.gh >= 2;
    card.fontSize = widget.opts.fontSize;
    int top = showLabel ? 42 : 14;
    int bottom = 30;
    int dia = cell.h - top - bottom;
    if (dia > cell.w - 36) {
        dia = cell.w - 36;
    }
    uint8_t shape = widget.opts.shape > 2 ? 0 : widget.opts.shape;
    bool percent = percentKind(widget.kind);
    bool donut = percent && shape == 1 && cell.w >= 150 && cell.h >= 110;
    bool loadBar = percent && shape == 0 && cell.h >= 64 && cell.w >= 160;
    int donutDia = cell.h >= 160 ? 72 : 56;
    if (donutDia > cell.w / 3) {
        donutDia = cell.w / 3;
    }
    card.donut = donut;
    card.dia = static_cast<int16_t>(donut ? donutDia : dia);
    card.clockFace = widget.kind == WidgetKind::Clock && cell.w >= 360 && cell.h >= 140;
    card.split = widget.kind == WidgetKind::Weather && cell.w >= 420 && cell.h >= 80 && cell.h < 180;

    lv_obj_t *root = lv_obj_create(lv_scr_act());
    plain(root);
    lv_obj_set_pos(root, cell.x, cell.y);
    lv_obj_set_size(root, cell.w, cell.h);
    lv_obj_set_style_radius(root, 16, 0);
    lv_obj_set_style_bg_color(root, pal.card, 0);
    lv_obj_set_style_bg_opa(root, LV_OPA_COVER, 0);
    lv_obj_set_style_border_color(root, pal.line, 0);
    lv_obj_set_style_border_width(root, 1, 0);
    lv_obj_set_style_clip_corner(root, true, 0);
    card.root = root;

    if (showLabel) {
        lv_obj_t *head = lv_obj_create(root);
        plain(head);
        lv_obj_set_size(head, cell.w - 24, 24);
        lv_obj_align(head, card.clockFace ? LV_ALIGN_TOP_MID : LV_ALIGN_TOP_LEFT, card.clockFace ? 0 : 12, 10);
        lv_obj_set_style_bg_opa(head, LV_OPA_TRANSP, 0);
        lv_obj_set_flex_flow(head, LV_FLEX_FLOW_ROW);
        lv_obj_set_flex_align(
            head,
            card.clockFace ? LV_FLEX_ALIGN_CENTER : LV_FLEX_ALIGN_START,
            LV_FLEX_ALIGN_CENTER,
            LV_FLEX_ALIGN_CENTER);
        lv_obj_set_style_pad_column(head, 6, 0);
        card.icon = addLabel(head, &lv_font_montserrat_16, pal.faint);
        lv_label_set_text(card.icon, iconOf(widget.kind));
        const char *title = labelOf(widget.kind);
        if (title[0]) {
            card.title = addLabel(head, bodyFont(), pal.faint);
            if (!card.clockFace) {
                lv_obj_set_width(card.title, cell.w - 24 - 28);
            }
            lv_label_set_text(card.title, title);
        }
    }

    card.value = addLabel(root, digitSmall(), pal.ink);
    card.sub = addLabel(root, bodyFont(), pal.muted);
    int subW = cell.w - 28;
    if (donut) {
        subW = cell.w - donutDia - 40;
    }
    if (subW < 48) {
        subW = cell.w - 28;
    }
    lv_obj_set_width(card.sub, subW);
    lv_obj_align(card.sub, LV_ALIGN_BOTTOM_LEFT, 14, loadBar ? -28 : -10);

    if (card.clockFace) {
        const lv_font_t *digits = preferLargeDigits(card) ? digitLarge() : digitSmall();
        lv_obj_t *col = lv_obj_create(root);
        plain(col);
        lv_obj_set_size(col, LV_SIZE_CONTENT, LV_SIZE_CONTENT);
        lv_obj_set_style_bg_opa(col, LV_OPA_TRANSP, 0);
        lv_obj_align(col, LV_ALIGN_CENTER, 0, showLabel ? 10 : 0);
        lv_obj_set_flex_flow(col, LV_FLEX_FLOW_COLUMN);
        lv_obj_set_flex_align(col, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
        lv_obj_set_style_pad_row(col, 6, 0);
        lv_obj_t *row = lv_obj_create(col);
        plain(row);
        lv_obj_set_size(row, LV_SIZE_CONTENT, LV_SIZE_CONTENT);
        lv_obj_set_style_bg_opa(row, LV_OPA_TRANSP, 0);
        lv_obj_set_flex_flow(row, LV_FLEX_FLOW_ROW);
        lv_obj_set_flex_align(row, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
        lv_obj_set_style_pad_column(row, 16, 0);
        card.hour = addLabel(row, digits, pal.ink);
        lv_label_set_text(card.hour, "--");
        lv_obj_t *dots = lv_obj_create(row);
        plain(dots);
        lv_obj_set_size(dots, 12, 44);
        lv_obj_set_style_bg_opa(dots, LV_OPA_TRANSP, 0);
        lv_obj_set_flex_flow(dots, LV_FLEX_FLOW_COLUMN);
        lv_obj_set_flex_align(dots, LV_FLEX_ALIGN_SPACE_BETWEEN, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
        lv_obj_t *dotHi = lv_obj_create(dots);
        plain(dotHi);
        lv_obj_set_size(dotHi, 8, 8);
        lv_obj_set_style_radius(dotHi, LV_RADIUS_CIRCLE, 0);
        lv_obj_set_style_bg_color(dotHi, pal.ink, 0);
        lv_obj_set_style_bg_opa(dotHi, LV_OPA_COVER, 0);
        lv_obj_t *dotLo = lv_obj_create(dots);
        plain(dotLo);
        lv_obj_set_size(dotLo, 8, 8);
        lv_obj_set_style_radius(dotLo, LV_RADIUS_CIRCLE, 0);
        lv_obj_set_style_bg_color(dotLo, pal.ink, 0);
        lv_obj_set_style_bg_opa(dotLo, LV_OPA_COVER, 0);
        card.minute = addLabel(row, digits, pal.ink);
        lv_label_set_text(card.minute, "--");
        showObj(card.value, false);
        showObj(card.sub, false);
        card.sub = lv_label_create(col);
        plain(card.sub);
        lv_obj_set_style_text_font(card.sub, &lv_font_montserrat_28, 0);
        lv_obj_set_style_text_color(card.sub, pal.muted, 0);
        lv_obj_set_style_text_align(card.sub, LV_TEXT_ALIGN_CENTER, 0);
        lv_label_set_text(card.sub, "--");
    }

    if (widget.kind == WidgetKind::Uptime && cell.w >= 160 && cell.h >= 88) {
        const lv_font_t *numFont = preferLargeDigits(card) ? digitLarge() : digitSmall();
        lv_obj_t *row = lv_obj_create(root);
        plain(row);
        lv_obj_set_size(row, LV_SIZE_CONTENT, LV_SIZE_CONTENT);
        lv_obj_set_style_bg_opa(row, LV_OPA_TRANSP, 0);
        lv_obj_align(row, LV_ALIGN_LEFT_MID, 16, showLabel ? 8 : 0);
        lv_obj_set_flex_flow(row, LV_FLEX_FLOW_ROW);
        lv_obj_set_flex_align(row, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_END, LV_FLEX_ALIGN_CENTER);
        lv_obj_set_style_pad_column(row, 4, 0);
        card.upHours = addLabel(row, numFont, pal.ink);
        lv_label_set_text(card.upHours, "--");
        lv_obj_t *hourMark = addLabel(row, &font_ui_20, pal.muted);
        lv_label_set_text(hourMark, "ч");
        card.upMins = addLabel(row, numFont, pal.ink);
        lv_label_set_text(card.upMins, "");
        lv_obj_t *minMark = addLabel(row, &font_ui_20, pal.muted);
        lv_label_set_text(minMark, "м");
        showObj(card.value, false);
    }

    if (widget.kind == WidgetKind::Devices) {
        card.deviceRows = cell.h < 88 ? 1 : (cell.h < 130 ? 2 : 3);
        lv_obj_t *list = lv_obj_create(root);
        plain(list);
        lv_obj_set_size(list, cell.w - 28, cell.h - (showLabel ? 46 : 24));
        lv_obj_align(list, LV_ALIGN_BOTTOM_MID, 0, -10);
        lv_obj_set_style_bg_opa(list, LV_OPA_TRANSP, 0);
        lv_obj_set_flex_flow(list, LV_FLEX_FLOW_COLUMN);
        lv_obj_set_flex_align(list, LV_FLEX_ALIGN_SPACE_EVENLY, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
        lv_obj_set_style_pad_row(list, 4, 0);
        for (uint8_t i = 0; i < 3; i++) {
            lv_obj_t *row = lv_obj_create(list);
            plain(row);
            lv_obj_set_size(row, cell.w - 28, LV_SIZE_CONTENT);
            lv_obj_set_style_bg_opa(row, LV_OPA_TRANSP, 0);
            lv_obj_set_flex_flow(row, LV_FLEX_FLOW_ROW);
            lv_obj_set_flex_align(row, LV_FLEX_ALIGN_SPACE_BETWEEN, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
            card.devName[i] = addLabel(row, bodyFont(), pal.muted);
            lv_label_set_long_mode(card.devName[i], LV_LABEL_LONG_DOT);
            lv_obj_set_width(card.devName[i], cell.w - 110);
            lv_label_set_text(card.devName[i], "");
            card.devPct[i] = addLabel(row, digitSmall(), pal.ink);
            lv_label_set_text(card.devPct[i], "");
            showObj(row, i < card.deviceRows);
        }
        showObj(card.value, false);
        showObj(card.sub, false);
    }

    if (widget.kind == WidgetKind::Prayer && cell.w >= 280) {
        bool roomy = cell.h >= 150;
        if (roomy) {
            lv_obj_t *now = lv_obj_create(root);
            plain(now);
            lv_obj_set_size(now, LV_SIZE_CONTENT, LV_SIZE_CONTENT);
            lv_obj_set_style_bg_opa(now, LV_OPA_TRANSP, 0);
            lv_obj_align(now, LV_ALIGN_TOP_LEFT, 16, showLabel ? 36 : 14);
            lv_obj_set_flex_flow(now, LV_FLEX_FLOW_COLUMN);
            lv_obj_set_style_pad_row(now, 2, 0);
            card.prayName = addLabel(now, &font_ui_20, pal.muted);
            lv_label_set_text(card.prayName, "--");
            card.prayTime = addLabel(now, &lv_font_montserrat_40, pal.ink);
            lv_label_set_text(card.prayTime, "--");
        }
        lv_obj_t *row = lv_obj_create(root);
        plain(row);
        lv_obj_set_width(row, cell.w - 24);
        lv_obj_set_height(row, LV_SIZE_CONTENT);
        lv_obj_set_style_bg_opa(row, LV_OPA_TRANSP, 0);
        lv_obj_align(row, roomy ? LV_ALIGN_BOTTOM_MID : LV_ALIGN_CENTER, 0, roomy ? -12 : (showLabel ? 8 : 0));
        lv_obj_set_flex_flow(row, LV_FLEX_FLOW_ROW);
        lv_obj_set_flex_align(row, LV_FLEX_ALIGN_SPACE_EVENLY, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
        for (int i = 0; i < 5; i++) {
            lv_obj_t *slot = lv_obj_create(row);
            plain(slot);
            lv_obj_set_size(slot, LV_SIZE_CONTENT, LV_SIZE_CONTENT);
            lv_obj_set_style_bg_color(slot, pal.raised, 0);
            lv_obj_set_style_bg_opa(slot, LV_OPA_TRANSP, 0);
            lv_obj_set_style_radius(slot, 8, 0);
            lv_obj_set_style_pad_hor(slot, 6, 0);
            lv_obj_set_style_pad_ver(slot, 4, 0);
            lv_obj_set_flex_flow(slot, LV_FLEX_FLOW_COLUMN);
            lv_obj_set_flex_align(slot, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
            lv_obj_set_style_pad_row(slot, 2, 0);
            card.prayMark[i] = addLabel(slot, &font_ui_16, pal.muted);
            lv_label_set_text(card.prayMark[i], prayerName(i));
            card.praySlot[i] = addLabel(slot, &font_ui_16, pal.ink);
            lv_label_set_text(card.praySlot[i], "--");
        }
        showObj(card.value, false);
        showObj(card.sub, false);
    }

    if (card.split) {
        lv_obj_t *left = lv_obj_create(root);
        plain(left);
        lv_obj_set_size(left, LV_SIZE_CONTENT, LV_SIZE_CONTENT);
        lv_obj_set_style_bg_opa(left, LV_OPA_TRANSP, 0);
        lv_obj_align(left, LV_ALIGN_LEFT_MID, 16, showLabel ? 8 : 0);
        lv_obj_set_flex_flow(left, LV_FLEX_FLOW_ROW);
        lv_obj_set_flex_align(left, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_END, LV_FLEX_ALIGN_CENTER);
        lv_obj_set_style_pad_column(left, 4, 0);
        lv_obj_set_parent(card.value, left);
        lv_obj_t *unit = addLabel(left, bodyFont(), pal.faint);
        lv_label_set_text(unit, "C");
        lv_obj_t *col = lv_obj_create(root);
        plain(col);
        lv_obj_set_size(col, LV_SIZE_CONTENT, LV_SIZE_CONTENT);
        lv_obj_set_style_bg_opa(col, LV_OPA_TRANSP, 0);
        lv_obj_align(col, LV_ALIGN_RIGHT_MID, -16, showLabel ? 6 : 0);
        lv_obj_set_flex_flow(col, LV_FLEX_FLOW_COLUMN);
        lv_obj_set_flex_align(col, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_END, LV_FLEX_ALIGN_CENTER);
        lv_obj_set_style_pad_row(col, 4, 0);
        for (int i = 0; i < 3; i++) {
            lv_obj_t *box = lv_obj_create(col);
            plain(box);
            lv_obj_set_style_bg_color(box, pal.raised, 0);
            lv_obj_set_style_bg_opa(box, LV_OPA_COVER, 0);
            lv_obj_set_style_radius(box, 6, 0);
            lv_obj_set_style_pad_hor(box, 8, 0);
            lv_obj_set_style_pad_ver(box, 3, 0);
            lv_obj_set_size(box, LV_SIZE_CONTENT, LV_SIZE_CONTENT);
            card.chip[i] = addLabel(box, bodyFont(), pal.muted);
            lv_label_set_text(card.chip[i], "");
        }
        showObj(card.sub, false);
    }

    if (donut) {
        lv_obj_t *arc = lv_arc_create(root);
        plain(arc);
        lv_obj_set_size(arc, donutDia, donutDia);
        lv_obj_align(arc, LV_ALIGN_TOP_RIGHT, -12, showLabel ? 34 : 14);
        lv_arc_set_rotation(arc, 270);
        lv_arc_set_bg_angles(arc, 0, 360);
        lv_arc_set_range(arc, 0, 100);
        lv_arc_set_value(arc, 0);
        lv_obj_set_style_arc_width(arc, 8, LV_PART_MAIN);
        lv_obj_set_style_arc_width(arc, 8, LV_PART_INDICATOR);
        lv_obj_set_style_arc_color(arc, lv_color_mix(pal.accent, pal.card, 55), LV_PART_MAIN);
        lv_obj_set_style_arc_color(arc, pal.accent, LV_PART_INDICATOR);
        lv_obj_set_style_bg_opa(arc, LV_OPA_TRANSP, LV_PART_KNOB);
        lv_obj_set_style_pad_all(arc, -2, LV_PART_KNOB);
        card.arc = arc;
    } else if (loadBar) {
        lv_obj_t *bar = lv_bar_create(root);
        plain(bar);
        lv_obj_set_size(bar, cell.w - 28, cell.h >= 120 ? 10 : 6);
        lv_obj_align(bar, LV_ALIGN_BOTTOM_MID, 0, -12);
        lv_bar_set_range(bar, 0, 100);
        lv_obj_set_style_bg_color(bar, pal.raised, LV_PART_MAIN);
        lv_obj_set_style_bg_opa(bar, LV_OPA_COVER, LV_PART_MAIN);
        lv_obj_set_style_bg_color(bar, pal.accent, LV_PART_INDICATOR);
        lv_obj_set_style_radius(bar, 5, LV_PART_MAIN);
        lv_obj_set_style_radius(bar, 5, LV_PART_INDICATOR);
        card.bar = bar;
    }

    if (widget.kind == WidgetKind::Cores) {
        int count = linkAlive(stats) ? stats.coreCount : 0;
        if (count > HOST_CORES) {
            count = HOST_CORES;
        }
        if (count > 0 && cell.h >= 72) {
            makeCubes(card, count);
        }
    }
    paintCard(card, widget, stats);
}

static void paintHeader(const PanelLayout &layout, uint8_t page, const HostStats &stats) {
    if (!layout.chrome.header) {
        return;
    }
    if (layout.chrome.title) {
        const char *title = page < layout.count ? layout.pages[page].title : "панель";
        headerTitle = addLabel(lv_scr_act(), bodyFont(), pal.ink);
        lv_obj_set_width(headerTitle, 200);
        lv_label_set_text(headerTitle, title[0] ? title : "панель");
        lv_obj_align(headerTitle, LV_ALIGN_TOP_LEFT, 16, 12);
    }
    if (layout.chrome.dots) {
        int count = layout.count > PANEL_MAX_PAGES ? PANEL_MAX_PAGES : layout.count;
        int gap = 22;
        if (count > 1) {
            int fit = 280 / count;
            if (fit < gap) {
                gap = fit < 8 ? 8 : fit;
            }
        }
        for (int i = 0; i < count; i++) {
            bool on = i == page;
            lv_obj_t *dot = lv_obj_create(lv_scr_act());
            plain(dot);
            lv_obj_set_size(dot, gap >= 14 ? 16 : 8, on ? 8 : 4);
            lv_obj_set_pos(dot, 230 + i * gap, on ? 16 : 18);
            lv_obj_set_style_radius(dot, 4, 0);
            lv_obj_set_style_bg_color(dot, on ? pal.accent : pal.line, 0);
            lv_obj_set_style_bg_opa(dot, LV_OPA_COVER, 0);
            dots[i] = dot;
        }
    }
    if (layout.chrome.clock) {
        char text[48];
        headerText(text, sizeof(text), stats);
        headerClock = addLabel(lv_scr_act(), bodyFont(), linkAlive(stats) ? pal.muted : pal.faint);
        lv_obj_set_width(headerClock, 280);
        lv_obj_set_style_text_align(headerClock, LV_TEXT_ALIGN_RIGHT, 0);
        lv_label_set_text(headerClock, text);
        lv_obj_align(headerClock, LV_ALIGN_TOP_RIGHT, -16, 12);
    }
}

static void flushCb(lv_disp_drv_t *drv, const lv_area_t *area, lv_color_t *color) {
    uint16_t *fb = fbPanel ? fbPanel->getFramebuffer() : nullptr;
    if (!fb) {
        lv_disp_flush_ready(drv);
        return;
    }
    int width = area->x2 - area->x1 + 1;
    for (int y = area->y1; y <= area->y2; y++) {
        uint16_t *dst = fb + static_cast<int32_t>(y) * 800 + area->x1;
        size_t bytes = static_cast<size_t>(width) * 2;
        memcpy(dst, color, bytes);
        color += width;
        uintptr_t start = reinterpret_cast<uintptr_t>(dst) & ~31u;
        uintptr_t end = (reinterpret_cast<uintptr_t>(dst) + bytes + 31u) & ~31u;
        Cache_WriteBack_Addr(static_cast<uint32_t>(start), static_cast<uint32_t>(end - start));
    }
    lv_disp_flush_ready(drv);
}

static void refresh() {
    if (ready) {
        lv_timer_handler();
    }
}

void uiAttach(Arduino_RGB_Display *panel) {
    fbPanel = panel;
    if (ready || !panel) {
        return;
    }
    lv_init();
    constexpr uint32_t lines = 80;
    constexpr uint32_t pixels = 800 * lines;
    auto *buf = static_cast<lv_color_t *>(heap_caps_malloc(pixels * sizeof(lv_color_t), MALLOC_CAP_SPIRAM | MALLOC_CAP_8BIT));
    if (!buf) {
        Serial.println("lvgl buf fail");
        return;
    }
    static lv_disp_draw_buf_t draw;
    static lv_disp_drv_t drv;
    lv_disp_draw_buf_init(&draw, buf, nullptr, pixels);
    lv_disp_drv_init(&drv);
    drv.hor_res = 800;
    drv.ver_res = 480;
    drv.flush_cb = flushCb;
    drv.draw_buf = &draw;
    lv_disp_t *disp = lv_disp_drv_register(&drv);
    if (!disp) {
        Serial.println("lvgl disp fail");
        return;
    }
    lv_theme_t *theme = lv_theme_default_init(disp, from565(RGB565(213, 221, 208)), from565(RGB565(213, 221, 208)), true, &lv_font_montserrat_16);
    lv_disp_set_theme(disp, theme);
    lv_obj_t *screen = lv_scr_act();
    plain(screen);
    lv_obj_set_style_bg_color(screen, from565(RGB565(9, 9, 11)), 0);
    lv_obj_set_style_bg_opa(screen, LV_OPA_COVER, 0);
    ready = true;
    Serial.println("ui lvgl");
}

void uiPump() {
    refresh();
}

static const PanelPage *currentPage(const PanelLayout &layout, uint8_t page) {
    if (layout.count == 0 || page >= layout.count) {
        return nullptr;
    }
    return &layout.pages[page];
}

void uiDraw(Arduino_GFX *gfx, const PanelLayout &layout, uint8_t page, const HostStats &stats) {
    (void)gfx;
    if (!ready) {
        return;
    }
    bindTheme(layout);
    if (!linkAlive(stats)) {
        drawWaitHost();
        refresh();
        return;
    }
    waitingHost = false;
    lv_obj_t *screen = lv_scr_act();
    lv_obj_clean(screen);
    dropWidgets();
    plain(screen);
    lv_obj_set_style_bg_color(screen, pal.bg, 0);
    lv_obj_set_style_bg_opa(screen, LV_OPA_COVER, 0);
    paintHeader(layout, page, stats);

    const PanelPage *shown = currentPage(layout, page);
    if (!shown || shown->count == 0) {
        lv_obj_t *empty = addLabel(screen, bodyFont(), pal.muted);
        lv_label_set_text(empty, "пустая панель");
        lv_obj_align(empty, LV_ALIGN_CENTER, 0, 0);
        refresh();
        return;
    }
    Cell cells[8];
    int count = pack(*shown, cells, layout.chrome.header);
    cardCount = count;
    builtCoreCount = coresOnPage(shown, stats);
    for (int i = 0; i < count; i++) {
        makeCard(cards[i], cells[i], shown->widgets[cells[i].index], stats);
    }
    refresh();
}

void uiUpdate(Arduino_GFX *gfx, const PanelLayout &layout, uint8_t page, const HostStats &stats) {
    if (!ready) {
        return;
    }
    bool live = linkAlive(stats);
    // live == waitingHost → смена состояния: ждали и пришли / были на связи и пропали
    if (live == waitingHost) {
        uiDraw(gfx, layout, page, stats);
        return;
    }
    if (!live) {
        refresh();
        return;
    }
    const PanelPage *shown = currentPage(layout, page);
    int cores = coresOnPage(shown, stats);
    if (cores != builtCoreCount) {
        uiDraw(gfx, layout, page, stats);
        return;
    }
    bindTheme(layout);
    if (headerClock) {
        char text[48];
        headerText(text, sizeof(text), stats);
        lv_obj_set_style_text_color(headerClock, pal.muted, 0);
        lv_label_set_text(headerClock, text);
    }
    if (!shown) {
        refresh();
        return;
    }
    for (int i = 0; i < cardCount; i++) {
        uint8_t index = cards[i].index;
        if (!cards[i].root || index >= shown->count) {
            continue;
        }
        paintCard(cards[i], shown->widgets[index], stats);
    }
    refresh();
}

void uiShowStatus(const char *title, const char *line2, const char *line3, bool ok) {
    if (!ready) {
        Serial.println("status err no-ui");
        return;
    }
    lv_obj_t *screen = lv_scr_act();
    lv_obj_clean(screen);
    dropWidgets();
    plain(screen);
    lv_color_t bg = from565(ok ? RGB565(16, 110, 56) : RGB565(24, 72, 160));
    lv_color_t accent = from565(ok ? RGB565(120, 255, 160) : RGB565(255, 220, 80));
    lv_color_t muted = from565(RGB565(200, 210, 230));
    lv_obj_set_style_bg_color(screen, bg, 0);
    lv_obj_set_style_bg_opa(screen, LV_OPA_COVER, 0);

    lv_obj_t *head = addLabel(screen, &lv_font_montserrat_28, from565(0xFFFF));
    lv_obj_set_width(head, 720);
    lv_label_set_text(head, title && title[0] ? title : "");
    lv_obj_align(head, LV_ALIGN_TOP_LEFT, 40, 120);
    if (line2 && line2[0]) {
        lv_obj_t *row = addLabel(screen, bodyFont(), accent);
        lv_obj_set_width(row, 720);
        lv_label_set_text(row, line2);
        lv_obj_align(row, LV_ALIGN_TOP_LEFT, 40, 180);
    }
    if (line3 && line3[0]) {
        lv_obj_t *row = addLabel(screen, bodyFont(), muted);
        lv_obj_set_width(row, 720);
        lv_label_set_text(row, line3);
        lv_obj_align(row, LV_ALIGN_TOP_LEFT, 40, 214);
    }
    lv_obj_t *foot = addLabel(screen, bodyFont(), muted);
    lv_label_set_text(foot, "Lumen panel");
    lv_obj_align(foot, LV_ALIGN_TOP_LEFT, 40, 280);
    refresh();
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
