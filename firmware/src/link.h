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
    float grokPercent;
    char grokEnd[12];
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
};

struct PanelWidget {
    WidgetKind kind;
    bool half;
    char label[40];
};

struct PanelPage {
    char title[48];
    PanelWidget widgets[6];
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

struct PanelLayout {
    PanelPage pages[6];
    uint8_t count;
    bool changed;
    PanelTheme theme;
};

void linkBegin();
void linkPoll(HostStats &stats, PanelLayout &layout);
void layoutDefault(PanelLayout &layout);
bool linkAlive(const HostStats &stats);
