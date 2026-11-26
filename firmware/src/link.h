#pragma once

#include <Arduino.h>

static constexpr int HOST_CORES = 32;

struct HostStats {
    bool fresh;
    uint32_t seenMs;
    float cpu;
    float cpuTemp;
    float cpuWatts;
    uint32_t cpuMhz;
    uint64_t memUsed;
    uint64_t memTotal;
    float gpuLoad;
    float gpuTemp;
    float gpuWatts;
    uint64_t gpuMemUsed;
    uint64_t gpuMemTotal;
    uint32_t gpuMhz;
    uint32_t uptime;
    char gpu[48];
    char host[32];
    char clock[8];
    char sec[4];
    char day[8];
    char wday[16];
    float cores[HOST_CORES];
    uint8_t coreKind[HOST_CORES];
    uint8_t coreCount;
    bool cursorKnown;
    bool cursorRun;
    uint32_t cursorMb;
    uint32_t cursorProcs;
    char cursorPlan[24];
    float cursorAuto;
    float cursorApi;
    float cursorTotal;
    bool cursorUnlimited;
    char cursorEnd[12];
    uint64_t diskUsed;
    uint64_t diskTotal;
    float weatherTemp;
    char weatherText[32];
    char weatherPlace[32];
    float weatherHum;
    float weatherFeels;
    float weatherWind;
    float weatherUv;
    char prayer[40];
    float printPct;
    int printLeft;
    char printName[48];
    char printState[8];
    float printNozzle;
    float printBed;
    bool printError;
    float grokPercent;
    char grokEnd[12];
    char topName[24];
    float topCpu;
    char gpuTopName[24];
    float gpuTop;
    char devices[96];
};

enum class WidgetKind : uint8_t {
    Clock = 0,
    Date,
    Weather,
    Cpu,
    Gpu,
    Ram,
    Vram,
    Disk,
    Cores,
    Uptime,
    Host,
    Cursor,
    Grok,
    Text,
    Board,
    Prayer,
    Print,
    Devices,
    Top,
};

struct WidgetOpts {
    bool showLabel;
    bool seconds;
    bool weekday;
    bool place;
    bool condition;
    bool humidity;
    bool feels;
    bool wind;
    bool uv;
    bool detail;
    bool temp;
    bool watts;
    bool bar;
    bool bytes;
    uint8_t shape;
    uint8_t font;
    /** 0 = auto; иначе целевой px (на плате → large/small). */
    uint8_t fontSize;
    bool pe;
};

struct PanelWidget {
    WidgetKind kind;
    uint8_t col;
    uint8_t row;
    uint8_t w;
    uint8_t h;
    char label[40];
    WidgetOpts opts;
};

struct PanelPage {
    char title[48];
    PanelWidget widgets[8];
    uint8_t count;
};

struct PanelTheme {
    uint8_t font;
    uint16_t ink;
    uint16_t bg;
    uint16_t card;
    uint16_t accent;
    uint16_t muted;
    uint16_t faint;
    uint16_t line;
    uint16_t raised;
};

struct PanelChrome {
    bool header;
    bool title;
    bool dots;
    bool clock;
};

static constexpr uint8_t PANEL_MAX_PAGES = 64;

struct PanelLayout {
    PanelPage pages[PANEL_MAX_PAGES];
    uint8_t count;
    bool changed;
    PanelTheme theme;
    PanelChrome chrome;
};

void linkBegin();
void linkPoll(HostStats &stats, PanelLayout &layout);
void layoutDefault(PanelLayout &layout);
bool linkAlive(const HostStats &stats);
/** -1 если не было PAGE; иначе индекс страницы с хоста */
int linkTakePage();
/** 0 если нет запроса; иначе scale для uiSendSnap после отрисовки */
uint8_t linkTakeSnap();
