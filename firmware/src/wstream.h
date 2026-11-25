#pragma once

#include <Arduino_GFX_Library.h>

void streamBegin();
void streamSetWifi(const char *ssid, const char *pass);
void streamSetHost(const char *hostPort);
void streamSetMode(bool on);
bool streamMode();
/** Тянет JPEG с хоста и blits на панель. Возвращает true если кадр обновлён. */
bool streamPoll(Arduino_RGB_Display *panel);
void streamPaintStatus(Arduino_GFX *gfx, const char *line1, const char *line2);
