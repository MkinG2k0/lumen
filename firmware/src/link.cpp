#include "link.h"

#include <stdlib.h>
#include <string.h>

static char line[1280];
static size_t len = 0;
static uint32_t lastBanner = 0;

static void copyToken(char *dst, size_t n, const char *src) {
    if (n == 0) {
        return;
    }
    size_t i = 0;
    while (src[i] && i + 1 < n) {
        dst[i] = src[i];
        i++;
    }
    dst[i] = 0;
}

static float parseFloat(const char *value) {
    if (strcmp(value, "na") == 0) {
        return NAN;
    }
    return static_cast<float>(atof(value));
}

static void parseCores(HostStats &stats, const char *value) {
    stats.coreCount = 0;
    if (value[0] == 0 || strcmp(value, "na") == 0) {
        return;
    }
    const char *cursor = value;
    while (*cursor && stats.coreCount < HOST_CORES) {
        stats.cores[stats.coreCount++] = static_cast<float>(atof(cursor));
        const char *comma = strchr(cursor, ',');
        if (!comma) {
            break;
        }
        cursor = comma + 1;
    }
}

static void apply(HostStats &stats, char *body) {
    char *token = strtok(body, " ");
    while (token) {
        char *eq = strchr(token, '=');
        if (eq) {
            *eq = 0;
            const char *key = token;
            const char *value = eq + 1;
            if (strcmp(key, "cpu") == 0) stats.cpu = parseFloat(value);
            else if (strcmp(key, "ct") == 0) stats.cpuTemp = parseFloat(value);
            else if (strcmp(key, "cw") == 0) stats.cpuWatts = parseFloat(value);
            else if (strcmp(key, "mhz") == 0) stats.cpuMhz = strtoul(value, nullptr, 10);
            else if (strcmp(key, "mu") == 0) stats.memUsed = strtoull(value, nullptr, 10);
            else if (strcmp(key, "mt") == 0) stats.memTotal = strtoull(value, nullptr, 10);
            else if (strcmp(key, "gl") == 0) stats.gpuLoad = parseFloat(value);
            else if (strcmp(key, "gt") == 0) stats.gpuTemp = parseFloat(value);
            else if (strcmp(key, "gw") == 0) stats.gpuWatts = parseFloat(value);
            else if (strcmp(key, "gmu") == 0) stats.gpuMemUsed = strtoull(value, nullptr, 10);
            else if (strcmp(key, "gmt") == 0) stats.gpuMemTotal = strtoull(value, nullptr, 10);
            else if (strcmp(key, "gmhz") == 0) stats.gpuMhz = strtoul(value, nullptr, 10);
            else if (strcmp(key, "up") == 0) stats.uptime = strtoul(value, nullptr, 10);
            else if (strcmp(key, "gpu") == 0) copyToken(stats.gpu, sizeof(stats.gpu), value);
            else if (strcmp(key, "host") == 0) copyToken(stats.host, sizeof(stats.host), value);
            else if (strcmp(key, "clk") == 0) copyToken(stats.clock, sizeof(stats.clock), value);
            else if (strcmp(key, "sec") == 0) copyToken(stats.sec, sizeof(stats.sec), value);
            else if (strcmp(key, "day") == 0) copyToken(stats.day, sizeof(stats.day), value);
            else if (strcmp(key, "wday") == 0) copyToken(stats.wday, sizeof(stats.wday), value);
            else if (strcmp(key, "cores") == 0) parseCores(stats, value);
            else if (strcmp(key, "cr") == 0) {
                stats.cursorKnown = strcmp(value, "na") != 0;
                stats.cursorRun = strcmp(value, "1") == 0;
            } else if (strcmp(key, "cm") == 0) stats.cursorMb = strtoul(value, nullptr, 10);
            else if (strcmp(key, "cn") == 0) stats.cursorProcs = strtoul(value, nullptr, 10);
            else if (strcmp(key, "cpl") == 0) copyToken(stats.cursorPlan, sizeof(stats.cursorPlan), value);
            else if (strcmp(key, "ca") == 0) stats.cursorAuto = parseFloat(value);
            else if (strcmp(key, "ci") == 0) stats.cursorApi = parseFloat(value);
            else if (strcmp(key, "cto") == 0) stats.cursorTotal = parseFloat(value);
            else if (strcmp(key, "cu") == 0) stats.cursorUnlimited = strcmp(value, "1") == 0;
            else if (strcmp(key, "ce") == 0) copyToken(stats.cursorEnd, sizeof(stats.cursorEnd), value);
            else if (strcmp(key, "du") == 0) stats.diskUsed = strtoull(value, nullptr, 10);
            else if (strcmp(key, "dt") == 0) stats.diskTotal = strtoull(value, nullptr, 10);
            else if (strcmp(key, "wt") == 0) stats.weatherTemp = parseFloat(value);
            else if (strcmp(key, "wc") == 0) copyToken(stats.weatherText, sizeof(stats.weatherText), value);
            else if (strcmp(key, "wp") == 0) copyToken(stats.weatherPlace, sizeof(stats.weatherPlace), value);
            else if (strcmp(key, "wh") == 0) stats.weatherHum = parseFloat(value);
            else if (strcmp(key, "gp") == 0) stats.grokPercent = parseFloat(value);
            else if (strcmp(key, "ge") == 0) copyToken(stats.grokEnd, sizeof(stats.grokEnd), value);
        }
        token = strtok(nullptr, " ");
    }
    stats.fresh = true;
    stats.seenMs = millis();
}

static PanelLayout scratch = {};
static bool inLay = false;

static WidgetKind kindOf(const char *name) {
    if (strcmp(name, "clock") == 0) return WidgetKind::Clock;
    if (strcmp(name, "date") == 0) return WidgetKind::Date;
    if (strcmp(name, "weather") == 0) return WidgetKind::Weather;
    if (strcmp(name, "cpu") == 0) return WidgetKind::Cpu;
    if (strcmp(name, "gpu") == 0) return WidgetKind::Gpu;
    if (strcmp(name, "ram") == 0) return WidgetKind::Ram;
    if (strcmp(name, "vram") == 0) return WidgetKind::Vram;
    if (strcmp(name, "disk") == 0) return WidgetKind::Disk;
    if (strcmp(name, "cores") == 0) return WidgetKind::Cores;
    if (strcmp(name, "uptime") == 0) return WidgetKind::Uptime;
    if (strcmp(name, "host") == 0) return WidgetKind::Host;
    if (strcmp(name, "cursor") == 0) return WidgetKind::Cursor;
    if (strcmp(name, "grok") == 0) return WidgetKind::Grok;
    if (strcmp(name, "board") == 0) return WidgetKind::Board;
    return WidgetKind::Text;
}

static void pushWidget(char *body) {
    if (scratch.count == 0) {
        return;
    }
    PanelPage &page = scratch.pages[scratch.count - 1];
    if (page.count >= 6) {
        return;
    }
    char *gap = strchr(body, ' ');
    if (!gap) {
        return;
    }
    *gap = 0;
    char *span = gap + 1;
    char *rest = strchr(span, ' ');
    const char *label = "";
    if (rest) {
        *rest = 0;
        label = rest + 1;
    }
    PanelWidget &widget = page.widgets[page.count++];
    widget.kind = kindOf(body);
    widget.half = strcmp(span, "half") == 0;
    copyToken(widget.label, sizeof(widget.label), label);
}

static void pushPage(const char *title) {
    if (scratch.count >= 6) {
        return;
    }
    PanelPage &page = scratch.pages[scratch.count++];
    memset(&page, 0, sizeof(page));
    copyToken(page.title, sizeof(page.title), title[0] ? title : "страница");
}

static void beginLay() {
    memset(&scratch, 0, sizeof(scratch));
    inLay = true;
}

static void commitLay(PanelLayout &layout) {
    inLay = false;
    if (scratch.count == 0) {
        return;
    }
    uint8_t count = scratch.count;
    layout = scratch;
    layout.count = count;
    layout.changed = true;
}

static void put(PanelPage &page, WidgetKind kind, bool half) {
    if (page.count >= 6) {
        return;
    }
    PanelWidget &widget = page.widgets[page.count++];
    widget.kind = kind;
    widget.half = half;
    widget.label[0] = 0;
}

void layoutDefault(PanelLayout &layout) {
    memset(&layout, 0, sizeof(layout));
    copyToken(layout.pages[0].title, sizeof(layout.pages[0].title), "Время");
    put(layout.pages[0], WidgetKind::Clock, false);
    put(layout.pages[0], WidgetKind::Date, true);
    put(layout.pages[0], WidgetKind::Weather, true);
    copyToken(layout.pages[1].title, sizeof(layout.pages[1].title), "Нагрузка");
    put(layout.pages[1], WidgetKind::Cpu, true);
    put(layout.pages[1], WidgetKind::Gpu, true);
    put(layout.pages[1], WidgetKind::Ram, true);
    put(layout.pages[1], WidgetKind::Disk, true);
    copyToken(layout.pages[2].title, sizeof(layout.pages[2].title), "Лимиты");
    put(layout.pages[2], WidgetKind::Cursor, false);
    put(layout.pages[2], WidgetKind::Grok, false);
    copyToken(layout.pages[3].title, sizeof(layout.pages[3].title), "Ядра");
    put(layout.pages[3], WidgetKind::Cores, false);
    layout.count = 4;
}

void linkBegin() {
    Serial.setRxBufferSize(2048);
    Serial.setTxBufferSize(2048);
    Serial.begin(115200);
    Serial.println("LUMEN-PANEL");
    lastBanner = millis();
}

void linkPoll(HostStats &stats, PanelLayout &layout) {
    while (Serial.available() > 0) {
        int raw = Serial.read();
        if (raw < 0) {
            break;
        }
        char ch = static_cast<char>(raw);
        if (ch == '\r') {
            continue;
        }
        if (ch != '\n') {
            if (len + 1 < sizeof(line)) {
                line[len++] = ch;
            }
            continue;
        }
        line[len] = 0;
        len = 0;
        if (strcmp(line, "?") == 0) {
            Serial.println("LUMEN-PANEL");
        } else if (strncmp(line, "LAY", 3) == 0) {
            beginLay();
        } else if (inLay && strcmp(line, "END") == 0) {
            commitLay(layout);
        } else if (inLay && line[0] == 'P' && line[1] == ' ') {
            pushPage(line + 2);
        } else if (inLay && line[0] == 'W' && line[1] == ' ') {
            pushWidget(line + 2);
        } else if (strncmp(line, "STAT ", 5) == 0) {
            inLay = false;
            apply(stats, line + 5);
        }
    }

    if (!linkAlive(stats) && millis() - lastBanner > 2000) {
        Serial.println("LUMEN-PANEL");
        lastBanner = millis();
    }
}

bool linkAlive(const HostStats &stats) {
    return stats.seenMs != 0 && millis() - stats.seenMs < 4000;
}
