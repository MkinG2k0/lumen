#pragma once

#include <Arduino_GFX_Library.h>

#include "link.h"

void uiAttach(Arduino_RGB_Display *panel);
void uiPump();
void uiDraw(Arduino_GFX *gfx, const PanelLayout &layout, uint8_t page, const HostStats &stats);
void uiUpdate(Arduino_GFX *gfx, const PanelLayout &layout, uint8_t page, const HostStats &stats);
/** Даунскейл кадра стекла в Serial: FRAME w h 565 n + RGB565 LE + ENDFRAME. scale 2|4. */
void uiSendSnap(uint8_t scale);
/** Статусный экран (Wi‑Fi и т.п.) через тот же framebuffer, что и виджеты. */
void uiShowStatus(const char *title, const char *line2, const char *line3, bool ok);
