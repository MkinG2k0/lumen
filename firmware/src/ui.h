#pragma once

#include <Arduino_GFX_Library.h>

#include "link.h"

void uiAttach(Arduino_RGB_Display *panel);
void uiDraw(Arduino_GFX *gfx, const PanelLayout &layout, uint8_t page, const HostStats &stats);
void uiUpdate(Arduino_GFX *gfx, const PanelLayout &layout, uint8_t page, const HostStats &stats);
