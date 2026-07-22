# Task 05: Реальный PI RPC клиент

**Проект:** PI Link — голосовое приложение для Anbernic RG35XX Pro  
**Ветка:** `develop`  
**Зависимости:** Task 01, 02, 03 (UI тесты), Task 04 (draft persist) — не блокируют

---

## Что нужно сделать

Заменить `PiRpcClient` stub (session.rs) на реальный клиент, общающийся с PI daemon. PI agent работает в режиме `pi --mode rpc` и принимает запросы, возвращая stream-ответы. Нужно определить протокол связи и реализовать его.

### Неизвестные (требуют исследования)

Перед реализацией нужно выяснить:

1. **Как PI daemon запускается?** — есть ли RPC-mode, какой транспорт?
   - Возможно: WebSocket, Unix socket, HTTP/REST, Named pipe?
   - Команда `pi --help` / `pi --mode rpc --help` на хосте (Mac с PI CLI)
   - Или документация PI RPC API

2. **Протокол сообщений?**
   - Формат запроса (prompt, модель, параметры)
   - Формат ответов (stream chunks, SSE?)
   - События: session start, token stream, session end, waiting for user input

3. **Где работает daemon?**
   - Опция A: На Mac (удалённо) — тогда Anbernic подключается по WiFi
   - Опция B: На самом Anbernic — маловероятно (PI CLI требует Python/Rust runtime)
   - Опция C: Облачный PI service — HTTP API через интернет

### Предположения (до подтверждения)

Наиболее вероятно — PI daemon на хосте (Mac или сервер), Anbernic подключается по локальной сети или интернету. Возможные протоколы:

- **WebSocket** (наиболее вероятен для streaming ответов)
- **HTTP REST + SSE** (Server-Sent Events)
- **gRPC** (менее вероятен для handheld device)

### Что нужно изменить в коде

#### session.rs — PiRpcClient
Текущий stub-методы:
```rust
pub fn new() -> Self  // → заменить на connect(url)
pub fn start_session(&mut self, prompt: &str)  // → реальный запрос
pub fn send_message(&mut self, content: &str)  // → follow-up message
pub fn poll(&mut self)  // → poll events от daemon
pub fn close_session(&mut self)  // → close/cancel
```

Новый интерфейс:
```rust
impl PiRpcClient {
    pub async fn connect(url: &str) -> Result<Self> { ... }
    pub fn send_prompt(&mut self, prompt: &str) { ... }      // stream-ответ
    pub fn send_reply(&mut self, content: &str) { ... }      // follow-up
    pub fn cancel(&mut self) { ... }                          // отмена
    pub fn poll_events(&mut self) -> Vec<SessionEvent> { ... } // события
}
```

#### Новые типы событий
```rust
pub enum SessionEvent {
    TokenChunk(String),           // stream токен
    SessionComplete,              // ответ готов
    UserInputRequired {           // PI задаёт вопрос с вариантами
        question: String,
        options: Vec<String>,     // пустой = "свой ответ"
    },
    Error(String),
}
```

#### app.rs — интеграция
- При `Mode::NewSession` submit → `rpc.send_prompt(&text)` вместо `rpc.start_session()`
- В Dashboard poll → `rpc.poll_events()` → обновлять Session
- При `UserInputRequired` → переход в `Mode::AnswerSelector` (Task 06)

#### Конфигурация
Способ задать URL PI daemon:
- Опция A: CLI-аргумент `--rpc-url ws://192.168.1.1:9000`
- Опция B: Переменная окружения `PI_RPC_URL`
- Опция C: Файл конфига `/storage/roms/ports/pilink/config.json`

Рекомендуется Опция B + C (fallback).

### Что нужно узнать в этой задаче

Прежде чем писать код:
1. Запустить `pi --mode rpc --help` (или аналог) на Mac с установленным PI CLI
2. Найти документацию PI RPC API (если есть)
3. Определить транспорт и формат сообщений
4. Записать findings в `anbernic_setup.md` §10 (PI RPC протокол)

### Acceptance criteria

- ✅ PiRpcClient подключается к реальному PI daemon
- ✅ Отправка запроса → stream токенов → сессия завершается
- ✅ TokenUsage обновляется в реальном времени
- ✅ Ошибки соединения отображаются в UI
- ✅ Переподключение при разрыве связи
- ✅ Модель из app отправляется в запросе (если поддерживается)

### Связь с проектом

Это ключевая задача, превращающая PI Link из standalone STT-приложения в полноценный клиент PI агента. После реализации:
- VoiceInput текст → PI daemon → stream-ответ → SessionView
- PI может задавать вопросы → AnswerSelector (Task 06)
- Токены и стоимость — реальные данные от daemon

### Возможные подходы к PI RPC

Если PI daemon не существует или документация недоступна, рассмотреть:

1. **PI CLI через subprocess:** запускать `pi query "текст"` как subprocess, парсить stdout
2. **PI API (если есть REST):** HTTP-запросы к облаку
3. **Custom local server:** простой HTTP server на Mac, который relay'ит в PI

Эти варианты задокументировать в `SESSION_SUMMARY.md` как fallback.
