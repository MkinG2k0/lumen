#include "wstream.h"

#include <Preferences.h>
#include <WiFi.h>
#include <esp_wifi.h>
#include <string.h>
#include "soc/soc.h"
#include "soc/rtc_cntl_reg.h"

#include "ui.h"

/**
 * Фаза 1g: экран = виджеты. Wi‑Fi.begin ОТКЛЮЧЁН — RF на JC8048 гасит RGB.
 * UART WIFI/HOST принимаем и пишем в NVS, associate не стартуем.
 */

static Preferences prefs;
static char ssid[64] = {};
static char pass[64] = {};
static char host[80] = {};
static bool modeOn = true;
static bool wifiArmed = false;
static bool wifiStarted = false;
static bool wifiOk = false;
static bool bodOff = false;
static uint32_t wifiStartMs = 0;
static uint32_t nextWifiTry = 0;
static char lastFail[64] = {};

static void copyTok(char *dst, size_t n, const char *src) {
    if (n == 0) return;
    size_t i = 0;
    while (src[i] && i + 1 < n) {
        dst[i] = src[i];
        i++;
    }
    dst[i] = 0;
}

static bool sameTok(const char *a, const char *b) {
    if (!a) a = "";
    if (!b) b = "";
    return strcmp(a, b) == 0;
}

static void disableBrownout() {
    if (bodOff) return;
    WRITE_PERI_REG(RTC_CNTL_BROWN_OUT_REG, 0);
    bodOff = true;
    Serial.println("brownout off");
}

void streamPaintStatus(Arduino_GFX *gfx, const char *line1, const char *line2) {
    (void)gfx;
    // Только UART — не трогаем FB во время RF (иначе чёрный экран).
    Serial.printf("wifi status: %s | %s\n", line1 ? line1 : "", line2 ? line2 : "");
}

void streamBegin() {
    modeOn = true;
    wifiArmed = false;
    lastFail[0] = 0;
    if (prefs.begin("lumen", true)) {
        String s = prefs.getString("ssid", "");
        String p = prefs.getString("pass", "");
        String h = prefs.getString("host", "");
        if (s.length()) copyTok(ssid, sizeof(ssid), s.c_str());
        if (p.length()) copyTok(pass, sizeof(pass), p.c_str());
        if (h.length()) copyTok(host, sizeof(host), h.c_str());
        prefs.end();
    }
    Serial.printf("wifi-phase1g idle ssid=%s (RF off)\n", ssid[0] ? ssid : "-");
}

static void saveWifiNvs() {
    if (!prefs.begin("lumen", false)) return;
    prefs.putString("ssid", ssid);
    prefs.putString("pass", pass);
    prefs.end();
}

static void saveHostNvs() {
    if (!prefs.begin("lumen", false)) return;
    prefs.putString("host", host);
    prefs.end();
}

void streamSetWifi(const char *nextSsid, const char *nextPass) {
    if (!nextSsid || !nextSsid[0]) return;
    const char *np = nextPass ? nextPass : "";
    bool same = sameTok(ssid, nextSsid) && sameTok(pass, np);
    copyTok(ssid, sizeof(ssid), nextSsid);
    copyTok(pass, sizeof(pass), np);
    if (!same) saveWifiNvs();

    if (!wifiArmed) {
        wifiArmed = true;
        // Дать виджетам порисоваться до RF.
        nextWifiTry = millis() + 8000;
        wifiStarted = false;
        wifiOk = false;
        lastFail[0] = 0;
        Serial.printf("wifi armed %s (begin in 8s)\n", ssid);
    } else if (!same) {
        wifiStarted = false;
        wifiOk = false;
        nextWifiTry = millis() + 3000;
        lastFail[0] = 0;
        if (WiFi.status() == WL_CONNECTED) {
            WiFi.disconnect(false);
            delay(20);
        }
    }
}

void streamSetHost(const char *hostPort) {
    if (!hostPort || !hostPort[0]) return;
    if (sameTok(host, hostPort)) return;
    copyTok(host, sizeof(host), hostPort);
    saveHostNvs();
}

void streamSetMode(bool on) {
    modeOn = on;
}

bool streamMode() {
    // Пока RF выключен — не уводим main в stream-only логику.
    return false;
}

static const char *statusName(wl_status_t st) {
    switch (st) {
        case WL_IDLE_STATUS: return "idle";
        case WL_NO_SSID_AVAIL: return "no-ssid";
        case WL_SCAN_COMPLETED: return "scan";
        case WL_CONNECTED: return "ok";
        case WL_CONNECT_FAILED: return "bad-pass";
        case WL_CONNECTION_LOST: return "lost";
        case WL_DISCONNECTED: return "disc";
        default: return "unknown";
    }
}

static void startWifiJoin(Arduino_GFX *gfx) {
    (void)gfx;
    // RF intentionally disabled — сохраняет RGB. См. phase1g.
    disableBrownout();
    Serial.printf("wifi begin SKIPPED [%s] (phase1g RF off, display first)\n", ssid);
    wifiStarted = true;
    wifiStartMs = millis();
    copyTok(lastFail, sizeof(lastFail), "RF off phase1g");
}

static void tickWifi(Arduino_GFX *gfx) {
    if (!ssid[0]) {
        Serial.println("wifi status: not configured");
        return;
    }

    wl_status_t st = WiFi.status();
    if (st == WL_CONNECTED) {
        if (!wifiOk) {
            wifiOk = true;
            wifiStarted = true;
            lastFail[0] = 0;
            WiFi.setTxPower(WIFI_POWER_MINUS_1dBm);
            Serial.printf("wifi ok %s -> %s\n", ssid, WiFi.localIP().toString().c_str());
        }
        return;
    }

    if (wifiOk) {
        wifiOk = false;
        snprintf(lastFail, sizeof(lastFail), "lost:%s", statusName(st));
        Serial.printf("wifi lost %s\n", statusName(st));
    }

    uint32_t now = millis();

    if (!wifiStarted && now < nextWifiTry) {
        static uint32_t lastWaitLog = 0;
        if (now - lastWaitLog > 1000) {
            lastWaitLog = now;
            Serial.printf("wifi wait %lus [%s]\n",
                          static_cast<unsigned long>((nextWifiTry - now + 999) / 1000), ssid);
        }
        return;
    }

    if (wifiStarted) {
        if (now - wifiStartMs < 30000) {
            static uint32_t lastJoinLog = 0;
            if (now - lastJoinLog > 2000) {
                lastJoinLog = now;
                Serial.printf("wifi joining %s (%s)\n", ssid, statusName(st));
            }
            return;
        }
        if (st == WL_NO_SSID_AVAIL) copyTok(lastFail, sizeof(lastFail), "no-ssid");
        else if (st == WL_CONNECT_FAILED) copyTok(lastFail, sizeof(lastFail), "bad-pass");
        else snprintf(lastFail, sizeof(lastFail), "timeout:%s", statusName(st));
        wifiStarted = false;
        WiFi.disconnect(false);
        nextWifiTry = now + 20000;
        Serial.printf("wifi fail %s, retry 20s\n", lastFail);
        return;
    }

    startWifiJoin(gfx);
}

bool streamPoll(Arduino_RGB_Display *panel) {
    (void)panel;
    if (!streamMode()) return false;
    tickWifi(panel);
    return wifiOk;
}
