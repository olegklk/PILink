---
title: Models Availability Troubleshooting
tags: [debug, models, rpc, launchd, env]
related: [[pi_rpc_protocol]], [[rpc_client_implementation]], [[dispatcher_relay]], [[model_selector_ui]]
---

# Почему в списке моделей нет OpenRouter (и других built-in провайдеров)

> Диагноз 2026-09-02: на устройстве ModelSelector показывает только локально добавленные
> модели (qwen-free, kimi-free, nvidia-nim, locallan-llm), а OpenRouter и прочие built-in
> провайдеры отсутствуют.

## TL;DR

PI включает в `get_available_models` **только провайдеров с найденной аутентификацией**.
Демон `pi-link-daemon` запускается через launchd, чьё окружение НЕ содержит API-ключей из
`~/.zshrc`. `auth.json` пуст → built-in провайдеры (anthropic, openai, openrouter, …) имеют
ноль auth → PI возвращает ноль их моделей. Локальные провайдеры из `~/.pi/agent/models.json`
имеют inline `apiKey` → работают в любом окружении.

## Цепочка (доказана по исходникам pi-coding-agent 0.84.4)

1. App шлёт `get_available_models` → PI: `session.modelRuntime.getAvailableSnapshot()`.
2. Snapshot строится в `updateModelSnapshot()`:
   ```js
   available: all.filter(model => this.snapshot.configuredProviders.has(model.provider))
   ```
3. `configuredProviders` = провайдеры, для которых `checkAuth()` вернул не-undefined
   (`runAvailabilityRefresh()`).
4. В реестре моделей (`getAvailable()`):
   ```js
   .flatMap(({provider, credential, auth}) => {
       if (!auth) return [];   // ← нет auth = ноль моделей
       ...
   })
   ```
5. `checkProviderAuth()`: OAuth credential ИЛИ API key (env var / credentials store).
   OpenRouter требует `OPENROUTER_API_KEY` (или OAuth через `pi /login`).

## Почему на Mac «работает», а на устройстве нет

- PI всегда запускается на Mac (relay/dispatcher). Разница — в окружении запуска:
  - **Mac local test**: релей стартуют из интерактивного shell → `.zshrc` экспортирует
    `OPENROUTER_API_KEY` → PI видит ключ → openrouter в списке (было 276 моделей).
  - **Устройство**: `pi-link-daemon` — LaunchAgent (`com.pilink.daemon`) → launchd env
    без ключей (`launchctl getenv OPENROUTER_API_KEY` пуст; `ps eww <pid>` — 0 вхождений).
- Проверка: `ps eww $(pgrep -f pi-link-daemon) | tr ' ' '\n' | grep OPENROUTER`

## Состояние auth на машине (2026-09-02)

- `~/.pi/agent/auth.json` — `{}` (нет сохранённых OAuth/API ключей).
- `~/.pi/agent/models.json` — 4 кастомных провайдера с inline `apiKey`:
  qwen-free (3 модели), kimi-free (1), nvidia-nim (1), locallan-llm (3).

## Семантика обновления snapshot (2026-09-02)

Ответ на вопрос «демон перечитывает состояние или запоминает при старте?»:

- RPC `get_available_models` возвращает **кэшированный snapshot** (`getAvailableSnapshot()`) —
  сам запрос НИКАКИХ проверок не запускает.
- Initial snapshot пуст (`{all:[],available:[]}`), заполняется синхронно при композиции
  провайдеров (`rebuildProviders()` → `updateModelSnapshot()`) из статического реестра моделей.
- Полный refresh (`queueAvailabilityRefresh` → `runAvailabilityRefresh`) происходит ТОЛЬКО:
  1. при вызове `getAvailable()` без providerId (не-RPC пути, TUI picker);
  2. при изменении auth (login/logout → `refreshProviderAvailability`);
  3. при явном `refresh()` flow (rebuild/composition changes).
- **Таймеров нет, retry нет, наблюдения за сетью нет.** В headless RPC-режиме демон
  фактически фиксирует состояние на старте. Если первый refresh упал (сеть) —
  snapshot остаётся старым/пустым, `availabilityError` записывается, автоматического
  повтора при появлении сети НЕТ. Лечится только рестартом демона или auth-изменением.
- **VPN нерелевантен для OpenRouter**: его auth = `envApiKeyAuth` — чисто локальный
  lookup env/credential (без сети), список моделей — статический объект
  `OPENROUTER_MODELS`. Сеть нужна только при реальном вызове модели.
  Даже работающий VPN не добавит OpenRouter в список без ключа в env демона.

## Credentials store (auth.json) — рекомендуемый фикс

- Путь: `~/.pi/agent/auth.json`, права 0600. Читается PI при ЛЮБОМ способе запуска
  (не зависит от env) — ModelRuntime.create({authPath}).
- Интерактивно (один раз на машину): TUI `pi` → `/login openrouter` → «API key» → вставить
  ключ. Или OAuth-браузер. CLI `pi auth` — read-only (print-api-key/print-bearer-token/check).
- Скриптово (идемпотентно, для install_daemon.sh):
  ```json
  { "openrouter": { "type": "api_key", "key": "sk-or-..." } }
  ```
  Валидатор принимает `{type:"api_key", key: string[, env: {string:string}]}` и
  `{type:"oauth", access, refresh, expires}`. После записи — рестарт демона
  (headless-демон не рефрешит snapshot по внешнему изменению; lazy reload
  auth.json есть, но триггера на пересчёт configuredProviders нет).
- Верификация (симуляция launchd): `env -i HOME=$HOME PATH=/usr/bin:/bin:/usr/local/bin \
  pi auth check --provider openrouter --json` → ожидаем
  `{"status":"ready","provider":"openrouter","authType":"api_key"}`;
  до фикса будет `{"status":"not_ready",...,"reason":"credentials_not_configured"}`.

## Варианты фикса

1. ~~launchctl setenv~~ — слетает после перезагрузки, не выбран.
2. ~~EnvironmentVariables в plist~~ — plist шаблонный, отказались.
3. **✅ РЕАЛИЗОВАНО (2026-09-02): credentials store через install_daemon.sh.**
   Скрипт `provision_auth()` при `install` и `restart` пишет `OPENROUTER_API_KEY`
   (из env установщика) в `~/.pi/agent/auth.json` — идемпотентный merge на bun
   (сохраняет прочих провайдеров), chmod 0600, skip если ключ не задан или уже
   актуален. Hot-rotation: меняете ключ в env → `./install_daemon.sh restart`.
   Проверено end-to-end: демон отдаёт 388 моделей (openrouter 380) при пустом env.
