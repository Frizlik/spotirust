<div align="center">

<img src="assets/readme-banner.svg" alt="SpotiRust — Cross-Platform Music Player & Library Client" width="100%" />

<br />

**SpotiRust** — лёгкий кроссплатформенный музыкальный плеер и органайзер медиатеки с открытым исходным кодом на **Rust + Dioxus 0.6** для **Windows**, **Android** и **iOS**.

*An independent, open-source cross-platform audio player and personal library client built with Rust + Dioxus 0.6.*

<p>
  <a href="https://github.com/Frizlik/spotirust/releases/latest">
    <img src="https://img.shields.io/github/v/release/Frizlik/spotirust?style=for-the-badge&color=10b981&label=Release" alt="Latest Release" />
  </a>
  <a href="https://github.com/Frizlik/spotirust/releases">
    <img src="https://img.shields.io/github/downloads/Frizlik/spotirust/total?style=for-the-badge&color=22d3ee&label=Downloads" alt="Total Downloads" />
  </a>
  <a href="https://github.com/Frizlik/spotirust/actions">
    <img src="https://img.shields.io/github/actions/workflow/status/Frizlik/spotirust/build.yml?style=for-the-badge&label=CI%20Build" alt="CI Build" />
  </a>
  <img src="https://img.shields.io/badge/Rust-Dioxus%200.6-orange?style=for-the-badge&logo=rust" alt="Rust + Dioxus 0.6" />
  <a href="LICENSE">
    <img src="https://img.shields.io/badge/License-MIT-34d399?style=for-the-badge" alt="MIT License" />
  </a>
</p>

<p>
  <a href="#-скачать">Скачать</a> •
  <a href="#-о-проекте">О проекте</a> •
  <a href="#-возможности">Возможности</a> •
  <a href="#-установка">Установка</a> •
  <a href="#-сборка-из-исходников">Сборка из исходников</a> •
  <a href="#-правовая-информация--legal-disclaimer">Правовая информация</a>
</p>

</div>

---

## 📥 Скачать

Все готовые сборки автоматически компилируются через **GitHub Actions** и публикуются в разделе **[Releases (последняя версия)](https://github.com/Frizlik/spotirust/releases/latest)**.

| Платформа | Формат | Системные требования | Особенности | Скачать |
| :--- | :---: | :--- | :--- | :---: |
| **Windows** | `.exe` | Windows 10 / 11 (x64) | NSIS-установщик, системный трей, SMTC, глобальные хоткеи, Discord RPC | [![Windows](https://img.shields.io/badge/Windows-.exe-0284c7?style=for-the-badge&logo=windows)](https://github.com/Frizlik/spotirust/releases/latest) |
| **Android** | `.apk` | Android 10–16 (ARM64) | Фоновый сервис, управление из шторки, адаптивная мобильная вёрстка | [![Android](https://img.shields.io/badge/Android-.apk-10b981?style=for-the-badge&logo=android)](https://github.com/Frizlik/spotirust/releases/latest) |
| **iOS** | `.ipa` | iOS 15+ (ARM64) | Dynamic Island, экран блокировки, виджеты WidgetKit, haptics | [![iOS](https://img.shields.io/badge/iOS-.ipa-334155?style=for-the-badge&logo=apple)](https://github.com/Frizlik/spotirust/releases/latest) |

> **Как скачать за 3 шага:**
> 1. Нажмите на кнопку своей платформы выше — откроется **[последний релиз](https://github.com/Frizlik/spotirust/releases/latest)**.
> 2. Прокрутите вниз до блока **Assets** (при необходимости раскройте его).
> 3. Нажмите на файл с расширением `.exe` (Windows), `.apk` (Android) или `.ipa` (iOS).

---

## 🎵 О проекте

**SpotiRust** — это независимый некоммерческий open-source проект, созданный для изучения кроссплатформенной разработки на **Rust + Dioxus 0.6** и удобного личного прослушивания музыки.

- **Единая кодовая база для 3 ОС:** ядро плеера, интерфейс, тексты, кэш и синхронизация работают одинаково на Windows, Android и iOS; платформозависимые модули ОС изолированы.
- **Локальное хранение и приватность:** приложение не имеет собственного бэкенд-сервера, не собирает телеметрию и не передаёт данные третьим лицам — настройки, статистика и сессии хранятся исключительно локально на вашем устройстве.
- **Поддержка локальных файлов:** воспроизводите собственную коллекцию аудио (`MP3`, `FLAC`, `WAV`, `M4A`, `OGG`) прямо с диска.
- **Работа с личными каталогами:** при желании можно подключить собственный аккаунт внешнего музыкального сервиса для просмотра своих плейлистов и медиатеки в едином интерфейсе. Профили разных платформ полностью изолированы друг от друга.

---

## ✨ Возможности

| Категория | Что внутри |
| :--- | :--- |
| **Аудио-движок** | Двухдековый плеер с **Gapless** и плавным **Crossfade** (`0–12 сек`), **10-полосный эквалайзер**, регулировка скорости/тональности, повтор фрагмента **A–B**, визуализаторы |
| **Медиатека и локальные файлы** | Поддержка локальных аудиопапок (`MP3` / `FLAC` / `WAV` / `M4A` / `OGG`), изолированные профили сервисов, поиск дубликатов, честный **Fisher-Yates Shuffle**, локальная статистика прослушиваний |
| **Тексты и интерфейс** | Синхронизированные **LRC**-тексты с точной перемоткой по клику и ручной подстройкой сдвига (`±0.5 сек`), перевод строк, адаптивный десктопный и мобильный UI, свайпы, динамические цветовые темы, карточки для шеринга |
| **Интеграции с ОС** | **Windows:** системный трей, глобальные горячие клавиши, оверлей медиаклавиш SMTC, Discord Rich Presence<br>**iOS:** фоновое аудио, Dynamic Island, Пункт управления, виджеты WidgetKit, виброотклик (Haptics)<br>**Android:** `PlaybackService` и системные медиа-уведомления в шторке |
| **Автообновления** | Встроенная проверка новых релизов напрямую через страницу GitHub Releases |

---

## 🚀 Установка

<details>
<summary><b>Windows (.exe)</b></summary>

1. Скачайте файл `.exe` из **[последнего релиза](https://github.com/Frizlik/spotirust/releases/latest)**.
2. Запустите установщик и следуйте подсказкам мастера.
3. Поскольку проект не имеет платной цифровой подписи (EV Code Signing), **Windows SmartScreen** может показать предупреждение о неизвестном издателе — это стандартно для открытых сборок: нажмите **«Подробнее» → «Выполнить в любом случае»**.

</details>

<details>
<summary><b>Android (.apk)</b></summary>

1. Скачайте файл `.apk` на телефон из **[последнего релиза](https://github.com/Frizlik/spotirust/releases/latest)**.
2. Откройте файл и при необходимости разрешите установку приложений из этого источника.
3. Поскольку приложение распространяется вне Google Play, система или **Play Protect** могут попросить подтвердить установку — проверьте источник (`github.com/Frizlik/spotirust`) и продолжите установку.

</details>

<details>
<summary><b>iOS (.ipa)</b></summary>

1. Скачайте файл `SpotiRust-iOS.ipa` из **[последнего релиза](https://github.com/Frizlik/spotirust/releases/latest)**.
2. Установите его на iPhone / iPad через **Sideloadly** (с Windows ПК), **SideStore / AltStore** (с автопродлением по Wi-Fi) или **TrollStore** (на поддерживаемых версиях iOS).
3. Подробная пошаговая инструкция с настройками «Режима разработчика» и доверия сертификату доступна в **[IOS_INSTALL_GUIDE.md](IOS_INSTALL_GUIDE.md)**.

</details>

---

## 🛠️ Сборка из исходников

Для самостоятельной сборки потребуются:
- **Rust** (`stable` toolchain) — [rustup.rs](https://rustup.rs/)
- **Dioxus CLI `0.6.3`**:
  ```bash
  cargo install dioxus-cli --version 0.6.3 --locked
  ```

Клонирование и запуск:

```bash
git clone https://github.com/Frizlik/spotirust.git
cd spotirust

# Запуск десктопной версии
cargo run --release

# Сборка NSIS-установщика для Windows
dx bundle --platform desktop --release --package-types nsis

# Проверка тестов
cargo test
```

Автоматическая сборка под **Windows**, **Android (ARM64)** и **iOS (ARM64)** описана в [`.github/workflows/build.yml`](.github/workflows/build.yml).

---

## ⚖️ Правовая информация / Legal Disclaimer

### Русский
- **SpotiRust** — независимый, некоммерческий open-source проект, созданный в личных и образовательных целях.
- Проект **не связан**, **не аффилирован**, **не поддерживается** и **не одобрен** компаниями Spotify AB, Yandex LLC, SoundCloud, Google / YouTube, Deezer или какими-либо иными правообладателями. Все упомянутые товарные знаки и названия принадлежат их законным владельцам и используются исключительно в описательных целях.
- Репозиторий и сборки приложения **не содержат, не хранят и не распространяют** защищённый авторским правом аудиоконтент и **не предназначены** для несанкционированного доступа или нарушения технических средств защиты (DRM).
- Пользователь самостоятельно несёт ответственность за соблюдение условий использования (Terms of Service) любых подключаемых им сторонних сервисов и законодательства своей страны.
- Исходный код распространяется по лицензии **[MIT](LICENSE)** «как есть» (AS IS), без каких-либо гарантий.

### English
- **SpotiRust** is an independent, non-commercial, open-source project developed for personal and educational purposes.
- This project is **not affiliated with, endorsed by, sponsored by, or officially connected to** Spotify AB, Yandex LLC, SoundCloud, Google / YouTube, Deezer, or any other third-party rights holders. All product names, logos, and trademarks are the property of their respective owners and are used solely for identification purposes.
- This repository and its release binaries **do not host, store, or distribute** copyrighted media content and are **not designed** to circumvent DRM or access controls.
- Users are solely responsible for complying with the Terms of Service of any third-party services they choose to connect and with applicable local laws.
- The source code is provided under the **[MIT License](LICENSE)**, "AS IS", without warranty of any kind.
