# The Assistant in the Rust session

A proposal for #1070, on the boundary decided in #1069. **Nothing here is built.** It replaces
`bin/nidara-agent`, which is installed and which nothing opens.

## What it is for

A person writes what they want and the desktop does it, or explains why not. Four kinds of request,
in the order they are built:

| Kind | Example | Needs |
|---|---|---|
| Ask | "Why is there no sound?" | Reading the desktop's state |
| Do | "Turn the brightness down and open the calendar" | Declared actions and settings |
| Change my setup | "Close windows with Super+Q" | Editing Nidara's own configuration, with undo |
| Work in another app | "Fill in this form" | Seeing and acting inside other apps |

Not in this design: working on Nidara's source, acting unasked, and remembering across
conversations. The first belongs to an outside agent; the other two are later decisions.

## The parts

```
 shell (the island)            draws the conversation and the questions
      │  Assistant1, over D-Bus
 nidara-assistant              a user service, started on demand
   ├─ providers ───────────►   the model, over the network
   ├─ actions ─────────────►   sessiond, Hyalo, apps
   └─ nidara-agent-broker      one per request: permission, limits, revocation
         └─ worker             the loop, contained: no network, key, files or session
```

| Part | Holds | Never |
|---|---|---|
| Shell | What is on screen | The key, the history or the model |
| `nidara-assistant` | The key while it is in use, the history, the connection to the model | Runs an action the broker has not allowed |
| Broker | What this request may do, and the answers given | Speaks to the model |
| Worker | The loop: what the model said, what to ask for next | Reaches the network, the key or the desktop |

The service is not part of the shell or of sessiond: a stuck model must not stop the bar or the
settings, and neither loads inference code.

**What containment does not solve.** Whatever the Assistant reads is sent to the chosen provider.
The worker cannot send it anywhere else, but the provider sees it. Settings and the first run say
so, and name the provider. Only a local model keeps it on the computer.

## The providers

One interface inside the service: send this conversation with these tools, receive text, tool
requests, usage or an error, and stop when told.

| Provider | How | When |
|---|---|---|
| Claude | Anthropic's official Rust SDK (`anthropic`) | First version |
| OpenAI and anything compatible, a local Ollama included | Our own small client | First version |
| Gemini | Its own client, or its compatible endpoint if that is enough | After, once compared |

About the SDK, checked on 2026-12-24 at version 0.5.0:

- It is official, Apache-2.0 and async on Tokio, which the session already uses. It gives typed
  streaming, retries, cancelling by dropping the request, and a mock client for tests.
- It is in beta: a minor version may break its interface. It is pinned, and its types stay in the
  Claude module.
- It asks for Rust 1.94.1. The session workspace declares 1.90 and would have to rise.
- It has no tool runner. We want our own loop anyway: permission is asked inside it.
- It speaks only to Claude, so the interface above is ours.

Rules for every provider:

- **The history only grows.** `bin/nidara-agent` empties old tool results before each request. The
  current Claude models check that the conversation around their thinking has not been edited, and
  can refuse it. Results are cut to size when they arrive, and shortening is left to the provider's
  own mechanism where it has one.
- **The history belongs to a provider and model.** Changing either starts a new conversation.
- **No model is chosen in silence.** The list comes from the provider, and a model that cannot use
  tools is refused when it is set up, not halfway through a request.
- **The key lives in the keyring** and is never written to settings, logs or the worker.
- **The person sees what a request used**, in tokens.

## Permission

The master switch in Settings → AI starts off and asks for the password to turn on, like every
switch there. The desktop's existing limits still apply underneath. After that, by risk:

| Risk | Examples | Asked |
|---|---|---|
| Low: seen at once and undone at once | Open a panel, launch an app, change the brightness | No question; the conversation shows what was done |
| Sensitive | Read a file or another app's window, change the configuration, take a picture | Once, always or never |
| Destructive or outward | Close a window with unsaved work, delete, send | Every time; "always" is not offered |

- Low risk without a question was decided on 2026-12-24. It is the one exception to the rule of
  2026-12-12 that each concrete permission gets its own question. An action is low risk only when
  its declaration says so, and one with no declaration is not offered at all.
- The question names the exact object and value, and is drawn by the shell, never by the worker.
- "Always" covers that kind of action in that app, and is listed in Settings → AI, where it is
  taken back.
- Stopping works from the conversation, the bar's indicator and Super+Shift+Esc. It cuts the
  request and ends the worker, and the conversation says what was already done.
- An action reports what changed. When that is unknown it says so, and it is never repeated alone.

## On screen

The bar's island, which already grows into the desktops' overview, gets a second mode. It is not
in the search: searching takes a moment and a conversation stays. The mode never changes by itself.

- **Open:** the conversation, a field, what it is doing now, and Stop.
- **Working, closed:** the island shows that it is working and opens on press.
- **A question:** in the conversation when open, and as a system dialog otherwise.
- **Not set up:** one button to Settings → AI, not an empty chat.

Built from kit components. A conversation bubble and a streaming text are probably missing, and go
into the kit first. The look is settled with a picture, in the design review.

## What has to change first

1. **The broker takes a request that develops** (step 1, done; a task still lives five minutes,
   to be decided with step 2). A model chooses values as it goes ("brightness to 40"). The
   worker *proposes* an action with values; the service checks it against the declaration and
   turns it into an exact offer. The worker still names no object the service did not give it.
2. **Every action declares** its arguments, effect, risk and whether it can be undone. This was
   decided in #1069; `crates/nidara-actions/` holds it (step 1, done).
3. **The worker's way to the model.** One more message on the same channel: the worker hands over
   the conversation and gets the reply. It never learns the address or the key.
4. **`allow-file-read` and `allow-file-write` are served by Config1**, or Settings cannot offer them.

## Steps

Each one is a pull request that can be judged alone.

1. The declarations on the actions (`crates/nidara-actions/`), and the broker's developing
   request, with invented data. **Done.**
2. `nidara-assistant` with the mock provider, then Claude and the compatible client. No screen: it
   is driven by a test.
3. Settings → AI: provider, key, model, and the permissions given.
4. The island's conversation. **The first version a person can use: Ask and Do.**
5. Changing my setup, with undo.
6. Other apps, moving `nidara-a11y`, `nidara-act`, `nidara-click` and `nidara-type` behind the
   broker, once.

`bin/nidara-agent` is deleted at step 4. Its tests against a pretend model are the list of cases
the new one must pass.

**Done** is the list in #806, each case against one hosted and one local model: open an app, change
a setting and read it back, diagnose the sound, edit a file and undo it, a permission taken away,
cancelling, an unreachable provider, malformed arguments, and a restart halfway.

## To decide

**Which provider Settings shows first.** Proposed: none preselected; Claude, a local model and
"another" side by side, each saying where the words go.
