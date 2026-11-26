#ifndef LV_CONF_H
#define LV_CONF_H

/* gcc 8 на Xtensa глотает обычный #include "lv_conf.h" после __has_include.
   Файл подключается через -include, а этот флаг не даёт LVGL включить его второй раз. */
#define LV_CONF_SKIP

#define LV_COLOR_DEPTH 16
#define LV_COLOR_16_SWAP 0

/* Пул в PSRAM: карточки, подписи и серии графика. */
#define LV_MEM_SIZE (128U * 1024U)
#define LV_MEM_POOL_INCLUDE <esp_heap_caps.h>
#define LV_MEM_POOL_ALLOC(size) heap_caps_malloc((size), MALLOC_CAP_SPIRAM | MALLOC_CAP_8BIT)

#define LV_TICK_CUSTOM 1
#define LV_TICK_CUSTOM_INCLUDE "Arduino.h"
#define LV_TICK_CUSTOM_SYS_TIME_EXPR (millis())

#define LV_FONT_MONTSERRAT_16 1
#define LV_FONT_MONTSERRAT_28 1
#define LV_FONT_MONTSERRAT_40 1
#define LV_FONT_DEFAULT &lv_font_montserrat_16

#endif
