# PI Link Screencast Script

> Duration: ~4 minutes. Read slowly, pause between screens.
> Camera: capture full screen of Anbernic or Mac app.

---

## Slide 1 — Concept & Architecture (25 sec)

**Screen:** Architecture diagram (Anbernic → Mac → Dispatcher → Relay → PI Agent)

```
PI Link is a thin client for the PI coding agent.
It runs on a handheld device like the Anbernic —
or on a Mac.

On my work computer there is a daemon
that starts with my user session.
It manages multiple PI harnesses —
one per project I am working on.

So we have a thin client on the Anbernic —
written in Rust and egui —
and a daemon on the Mac,
ready to go.
```

*Pause 2 sec, cut to the app running*

---

## Slide 2 — Project Selector & Keyboard (25 sec)

**Screen:** Project Selector, then On-Screen Keyboard

```
The client asks for a list of project folders.
I can connect to more than one at a time.
I can also create a new project
by typing a new folder path.

On the device, I use the on-screen keyboard.
It supports language switching.
Long press for capitals.
Tab switches to edit mode —
the text gets bigger and I can move the cursor.

When I am done, I press the menu button
and select Send.
If I just leave, the text is saved as a draft
so I can come back and finish later.
```

*Action: show keyboard, type a path, open menu, show Save Draft*

---

## Slide 3 — Connecting to a Project (5 sec)

**Screen:** Project Selector, selecting a project

```
I select a project folder to start working.
The client sends a request
to the relay dispatcher on the Mac.
```

*Action: press A on a project*

---

## Slide 4 — Dispatcher & Relay (15 sec)

**Screen:** Architecture diagram showing multiple relays

```
The dispatcher starts a relay process
on a free port.
It also starts a headless PI process
in RPC mode for each project folder.

Here you can see — one relay
and one PI instance per project.
They stay running in the background.
```

*Action: highlight the relay and PI boxes on diagram*

---

## Slide 5 — Dashboard (15 sec)

**Screen:** Dashboard with model name, status, sessions

```
The app switches to the project dashboard.
Here I can see the current LLM model,
the connection status,
and my previous sessions.

I can open the last session right away
or browse the full list of all sessions.
```

*Action: press Tab to show focus on model, then sessions*

---

## Slide 6 — Viewing a Session (15 sec)

**Screen:** Session View with messages

```
When I open a session,
I see all message types:
user prompts, thinking blocks,
tool calls, and assistant responses.

I can scroll line by line with the d-pad
or page by page with L1 and R1 buttons.
```

*Action: scroll through messages, show thinking block, tool call*

---

## Slide 7 — Sending a Prompt (10 sec)

**Screen:** Text input screen

```
I can continue any session
by opening the text input.
On the device, voice input appears here.
On the Mac, I just use the keyboard.
```

*Action: press A to open input*

---

## Slide 8 — Getting a Response (10 sec)

**Screen:** Session View with streaming response

```
Let me type a simple request.
The session continues
and I get a response from PI.
```

*Action: type a prompt, send it, show streaming response*

---

## Tips

- Speak at half your normal speed
- Pause 1 second between sentences
- Let each screen settle for 2 seconds before speaking
- Use screen recording with mouse cursor visible
