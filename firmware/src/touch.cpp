#include "touch.h"

#include <Wire.h>

static constexpr int PIN_SDA = 19;
static constexpr int PIN_SCL = 20;
static constexpr int PIN_INT = 18;
static constexpr int PIN_RST = 38;
static constexpr uint16_t REG_PRODUCT = 0x8140;
static constexpr uint16_t REG_STATUS = 0x814E;
static constexpr uint16_t REG_POINT = 0x8150;

static uint8_t address = 0;
static bool wasDown = false;
static uint32_t lastEdge = 0;

static bool writeReg(uint8_t addr, uint16_t reg, uint8_t value) {
    Wire.beginTransmission(addr);
    Wire.write(static_cast<uint8_t>(reg >> 8));
    Wire.write(static_cast<uint8_t>(reg & 0xFF));
    Wire.write(value);
    return Wire.endTransmission() == 0;
}

static bool readReg(uint8_t addr, uint16_t reg, uint8_t *buf, size_t count) {
    Wire.beginTransmission(addr);
    Wire.write(static_cast<uint8_t>(reg >> 8));
    Wire.write(static_cast<uint8_t>(reg & 0xFF));
    if (Wire.endTransmission(false) != 0) {
        return false;
    }
    if (Wire.requestFrom(addr, static_cast<uint8_t>(count)) != count) {
        return false;
    }
    for (size_t i = 0; i < count; i++) {
        buf[i] = Wire.read();
    }
    return true;
}

static void selectAddress(bool high) {
    pinMode(PIN_INT, OUTPUT);
    pinMode(PIN_RST, OUTPUT);
    digitalWrite(PIN_RST, LOW);
    digitalWrite(PIN_INT, high ? HIGH : LOW);
    delay(20);
    digitalWrite(PIN_RST, HIGH);
    delay(20);
    pinMode(PIN_INT, INPUT);
    delay(80);
}

static bool productOk(uint8_t addr) {
    uint8_t id[4] = {0, 0, 0, 0};
    if (!readReg(addr, REG_PRODUCT, id, 4)) {
        return false;
    }
    return id[0] == '9' && id[1] == '1' && id[2] == '1';
}

bool touchBegin() {
    Wire.begin(PIN_SDA, PIN_SCL, 400000);
    const uint8_t candidates[2] = {0x5D, 0x14};
    for (uint8_t addr : candidates) {
        selectAddress(addr == 0x14);
        if (productOk(addr)) {
            address = addr;
            return true;
        }
    }
    address = 0;
    return false;
}

int touchSide() {
    if (address == 0) {
        return -1;
    }
    uint8_t status = 0;
    if (!readReg(address, REG_STATUS, &status, 1)) {
        return -1;
    }
    uint8_t points = status & 0x0F;
    bool down = (status & 0x80) && points > 0;
    int side = -1;
    if (down && !wasDown && millis() - lastEdge > 280) {
        // 0x8150 = XL, 0x8151 = XH, 0x8152 = YL, 0x8153 = YH (track id is 0x814F)
        uint8_t point[4] = {};
        if (readReg(address, REG_POINT, point, sizeof(point))) {
            int x = point[0] | ((point[1] & 0x0F) << 8);
            if (x > 799) {
                x = 799;
            }
            side = x < 400 ? 0 : 1;
            lastEdge = millis();
        }
    }
    if (status & 0x80) {
        writeReg(address, REG_STATUS, 0);
    }
    wasDown = down;
    return side;
}

uint8_t touchAddress() {
    return address;
}
