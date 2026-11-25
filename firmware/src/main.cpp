#include <Arduino.h>
#include <Arduino_GFX_Library.h>

#include "link.h"
#include "wstream.h"
#include "touch.h"
#include "ui.h"

static constexpr int PIN_BL = 2;

extern "C" int Cache_WriteBack_Addr(uint32_t addr, uint32_t size);

static Arduino_ESP32RGBPanel *bus = nullptr;
static Arduino_RGB_Display *panel = nullptr;
static Arduino_GFX *gfx = nullptr;
static HostStats stats = {};
static PanelLayout layout = {};
static uint8_t page = 0;
static bool painted = false;
static uint32_t lastDraw = 0;
static bool wifiWasOk = false;

static uint8_t shift(uint8_t current, int dir, uint8_t count) {
    if (count < 2) {
        return 0;
    }
    int next = static_cast<int>(current) + dir;
    if (next < 0) {
        next = count - 1;
    }
    if (next >= count) {
        next = 0;
    }
    return static_cast<uint8_t>(next);
}

static void backlightOn() {
    ledcSetup(0, 4000, 8);
    ledcAttachPin(PIN_BL, 0);
    ledcWrite(0, 255);
}

static void canaryFill(uint16_t color) {
    if (!panel) return;
    uint16_t *fb = panel->getFramebuffer();
    if (!fb) return;
    const size_t n = 800u * 480u;
    for (size_t i = 0; i < n; i++) {
        fb[i] = color;
    }
    Cache_WriteBack_Addr(reinterpret_cast<uint32_t>(fb), static_cast<uint32_t>(n * 2u));
}

static bool displayBegin() {
    bus = new Arduino_ESP32RGBPanel(
        40, 41, 39, 42,
        45, 48, 47, 21, 14,
        5, 6, 7, 15, 16, 4,
        8, 3, 46, 9, 1,
        0, 8, 4, 8,
        0, 8, 4, 8,
        1, 12000000); // как в рабочем port-test
    panel = new Arduino_RGB_Display(800, 480, bus, 0, false);
    if (!panel->begin()) {
        return false;
    }
    gfx = panel;
    uiAttach(panel);
    return true;
}

void setup() {
    stats.cpu = NAN;
    stats.cpuTemp = NAN;
    stats.cpuWatts = NAN;
    stats.gpuLoad = NAN;
    stats.gpuTemp = NAN;
    stats.gpuWatts = NAN;
    stats.cursorAuto = NAN;
    stats.cursorApi = NAN;
    stats.cursorTotal = NAN;
    stats.weatherTemp = NAN;
    stats.weatherHum = NAN;
    stats.weatherFeels = NAN;
    stats.weatherWind = NAN;
    stats.grokPercent = NAN;
    layoutDefault(layout);
    linkBegin();
    Serial.println("BUILD wifi-phase1g-2026-11-25");
    streamBegin();
    backlightOn();
    bool shown = displayBegin();
    bool touch = touchBegin();
    Serial.printf(
        "display %s psram %u touch 0x%02X stream %d\n",
        shown ? "ok" : "fail",
        static_cast<unsigned>(ESP.getPsramSize()),
        touchAddress(),
        streamMode() ? 1 : 0);
    if (gfx) {
        gfx->setUTF8Print(true);
        gfx->setTextWrap(false);
        // Как port-test: сначала сырой FB, потом виджеты.
        canaryFill(static_cast<uint16_t>(RGB565(0, 220, 40)));
        Serial.println("canary green");
        delay(300);
        uiDraw(gfx, layout, page, stats);
        painted = true;
        lastDraw = millis();
        Serial.println("uiDraw done");
    }
}

void loop() {
    linkPoll(stats, layout);
    int side = touchSide();
    uint8_t count = layout.count == 0 ? 1 : layout.count;
    if (page >= count) {
        page = 0;
    }
    int hostPage = linkTakePage();
    bool turnedPage = false;
    if (hostPage >= 0 && count > 0) {
        page = static_cast<uint8_t>(hostPage % count);
        turnedPage = true;
    } else if (side >= 0 && count > 1) {
        page = shift(page, side == 0 ? -1 : 1, count);
        turnedPage = true;
        if (streamMode()) {
            Serial.printf("TOUCH %d\n", side == 0 ? 0 : 1);
        }
    }

    // Wi‑Fi только фон. Экран всегда виджеты — не уходим в status-only.
    bool wifiReady = false;
    if (streamMode() && panel) {
        wifiReady = streamPoll(panel);
        if (wifiReady && !wifiWasOk) {
            painted = false; // полный кадр сразу после associate
            Serial.println("wifi ok → redraw widgets");
        }
        wifiWasOk = wifiReady;
    }

    uint32_t now = millis();
    if (!gfx) {
        delay(8);
        return;
    }
    bool turned = turnedPage || layout.changed || !painted;
    if (layout.changed && page >= layout.count) {
        page = 0;
    }
    layout.changed = false;
    if (turned) {
        uiDraw(gfx, layout, page, stats);
        painted = true;
        stats.fresh = false;
        lastDraw = now;
    } else if (stats.fresh || now - lastDraw > 1000) {
        uiUpdate(gfx, layout, page, stats);
        stats.fresh = false;
        lastDraw = now;
    }
    uint8_t snap = linkTakeSnap();
    if (snap) {
        stats.seenMs = millis();
        uiSendSnap(snap);
        stats.seenMs = millis();
    }
    delay(8);
}
