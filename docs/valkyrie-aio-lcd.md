# Valkyrie E-Series AIO LCD — контекст интеграции в Lumen

## Цель
Сделать в Lumen аналог софта **Myth.Cool** (`https://www.my-valkyrie.com/pages/software`) для управления экраном водяного охлаждения **Valkyrie E-Series Cooling**.

Первый этап: подключение к панели по USB из Lumen (через Rust `hidapi`) и вывод текущего времени.

## Оборудование и USB/HID параметры (проверено в системе)
- **Устройство:** Valkyrie E-Series Cooling (карта памяти не установлена)
- **USB Hub (родитель):** `USB\VID_067B&PID_2586\6&23e5f4ba&0&2`
- **USB InstanceId:** `USB\VID_0416&PID_5203\A02014090304`
- **HID InstanceId:** `HID\VID_0416&PID_5203\8&5D78833&0&0000`
- **HID Path:** `\\?\hid#vid_0416&pid_5203#8&5d78833&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}`
- **VID / PID:** `0x0416` / `0x5203` (`Ver: 0000`)
- **Manufacturer / Product:** `Nuvoton` / `HID Transfer`
- **HID Caps:**
  - `UsagePage`: `0x0001`, `Usage`: `0x0000`
  - `InputReportByteLength`: `65` (Report ID + 64 байта)
  - `OutputReportByteLength`: `65` (Report ID + 64 байта)
  - `FeatureReportByteLength`: `0`
- **Доступ:** открывается с `GENERIC_READ | GENERIC_WRITE` и `FILE_SHARE_READ | FILE_SHARE_WRITE` без ошибок; без команд не шлёт unsolicited input-репорты.

## Что уже проверено по Myth.Cool и открытым проектам
1. **Публичные репозитории** (`itsmylife44/LcdFusion`, `hogancv/valkyrie-240-lcd`, `ZGMFX01A/MythCool-Lite`) работают с другими ревизиями Valkyrie на чипе **MacroSilicon MS9132 (`VID_345F&PID_9132`)** (libusb + UYVY bulk-поток). В нашей системе устройств `345F:9132` нет (подтверждено и логами `MSDisplayAddon.node`: `The number of devices for MSDisplay is 0`).
2. **Установленная Myth.Cool:**
   - Бинарник: `C:\Program Files (x86)\Myth.Cool\MythCool.exe` (версия `1.0.1141.425`)
   - Пакеты приложения: `C:\Users\mk\AppData\Local\MythCool\Apps\bd41175b47bf495092afff37c016a8e3\1.0.1305.425\webapp.gpk` и `...\Apps\main3e4a22944fe89056fb10865dc315\1.0.1141.425\win32\`
   - Внутри `app1305` присутствуют модули `windows/background/js/vkGlaDevice.js`, `sendMythCoolSensorInfo.js`, `windows/pages/assets/js/waterSensor.3656888a.js`, но скрипты внутри `.gpk` зашифрованы.
   - Индикатор `Not Connected` в правом верхнем углу окна `Myth.Cool` относится к подключению телефона, а не к USB-экрану водянки — сама программа с водянкой работает.

## Что нужно для продолжения (следующий шаг)
Так как протокол 64-байтных HID-команд для `0416:5203` не описан в открытых источниках, нужно снять короткий USB-дамп обмена `MythCool.exe` с `0416:5203`:

1. Установить **Wireshark** с компонентом **USBPcap**.
2. Запустить захват на `USBPcap`-интерфейсе, к которому подключен `VID_0416&PID_5203`.
3. В `Myth.Cool` выбрать профиль **Time & Date**, нажать **Apply** и подождать ~5 секунд.
4. Сохранить `.pcapng` файл и передать путь к нему.

После разбора `.pcapng`:
- Реализовать бэкенд-модуль в `src-tauri/src/features/` через уже подключённый в [src-tauri/Cargo.toml](file:///c:/Users/mk/Projects/lumen/src-tauri/Cargo.toml) крейт `hidapi = "2"`.
- Зарегистрировать фичу в [features.json](file:///c:/Users/mk/Projects/lumen/features.json) и добавить UI в `src/features/` для подключения к панели и вывода времени.
