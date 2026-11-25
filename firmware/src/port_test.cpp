/** Проверка экрана: сырой FB + Cache_WriteBack. Без Wi‑Fi. */
#include <Arduino.h>
#include <Arduino_GFX_Library.h>

static constexpr int PIN_BL = 2;

extern "C" int Cache_WriteBack_Addr(uint32_t addr, uint32_t size);

static Arduino_ESP32RGBPanel *bus = nullptr;
static Arduino_RGB_Display *panel = nullptr;

static void backlightOn() {
    ledcSetup(0, 4000, 8);
    ledcAttachPin(PIN_BL, 0);
    ledcWrite(0, 255);
}

static void rawFill(uint16_t color) {
    uint16_t *fb = panel->getFramebuffer();
    if (!fb) {
        Serial.println("ERR no fb");
        return;
    }
    const size_t n = 800u * 480u;
    for (size_t i = 0; i < n; i++) {
        fb[i] = color;
    }
    Cache_WriteBack_Addr(reinterpret_cast<uint32_t>(fb), static_cast<uint32_t>(n * 2u));
    Serial.printf("rawFill color=%04x mid=%04x fb=%p\n", color, fb[800 * 240 + 400], (void *)fb);
}

void setup() {
    Serial.begin(115200);
    delay(300);
    Serial.println("BUILD port-test-raw-2026-11-25");
    backlightOn();
    Serial.println("backlight 255");

    bus = new Arduino_ESP32RGBPanel(
        40, 41, 39, 42,
        45, 48, 47, 21, 14,
        5, 6, 7, 15, 16, 4,
        8, 3, 46, 9, 1,
        0, 8, 4, 8,
        0, 8, 4, 8,
        1, 12000000);
    panel = new Arduino_RGB_Display(800, 480, bus, 0, false);
    if (!panel->begin()) {
        Serial.println("display FAIL");
        return;
    }
    Serial.println("display begin ok");

    // 1) сырой FB — пурпурный
    rawFill(static_cast<uint16_t>(RGB565(255, 0, 180)));
    delay(800);
    // 2) зелёный
    rawFill(static_cast<uint16_t>(RGB565(0, 220, 40)));
    delay(400);

    panel->setUTF8Print(true);
    panel->setTextWrap(false);
    panel->setTextColor(0xFFFF);
    panel->setFont(u8g2_font_10x20_t_cyrillic);
    panel->setCursor(40, 160);
    panel->print("PORT TEST RAW");
    panel->setCursor(40, 210);
    panel->print("COM9 = panel");
    rawFill(static_cast<uint16_t>(RGB565(0, 220, 40))); // текст затрём fill — ок, цвет важнее
    // текст поверх через GFX + flush
    panel->fillScreen(static_cast<uint16_t>(RGB565(0, 220, 40)));
    panel->setTextColor(0xFFFF);
    panel->setFont(u8g2_font_10x20_t_cyrillic);
    panel->setCursor(40, 160);
    panel->print("PORT TEST RAW");
    panel->setCursor(40, 210);
    panel->print("esli vidish - RGB OK");
    {
        uint16_t *fb = panel->getFramebuffer();
        if (fb) {
            Cache_WriteBack_Addr(reinterpret_cast<uint32_t>(fb), 800u * 480u * 2u);
        }
    }
    Serial.println("painted PORT TEST RAW");
}

void loop() {
    static uint32_t n = 0;
    delay(1000);
    Serial.printf("port-test alive %lu bl=%u\n", static_cast<unsigned long>(++n), 255u);
    // каждые 3с снова заливка — если DMA ожил, экран мигнёт
    if ((n % 3) == 0) {
        uint16_t c = (n / 3) % 2 ? static_cast<uint16_t>(RGB565(0, 220, 40))
                                  : static_cast<uint16_t>(RGB565(255, 0, 180));
        rawFill(c);
    }
}
