---
name: mnemo-ui-conventions
description: Required conventions for building or changing any part of the Mnemo iced 0.14 user interface (the stage, the sidebar and its drawers, the conversation, viewer controls, run panel, editor, cards, buttons): the Graphite look and style helpers in ui.rs, the message/update/view structure, layout rules and the iced 0.14 API pitfalls already hit. Use whenever a request adds or restyles a screen, panel, button, card or other widget.
---

# Mnemo UI conventions (iced 0.14)

The look is **Graphite**: a calm, professional dark window in neutral greys. The stage, the
darkest surface, holds one picture at a time and the picture brings the only colour. The
conversation sits beside it on a slightly lighter page. One typeface (Hanken Grotesk) in a
few sizes does the work that decoration would do elsewhere, and the one main action on a
screen is a near-white button. The learner turned down the look before this one (navy,
gold, pixel lettering, a mascot) as cheap, so add no pixel art, mascots, bright accents,
textures, gradients or shadows for effect. Only the 8-bit lesson videos (`eightbit`) are
pixel art, which the learner asked for there. Follow this so new screens look like they belong.

What the look is for: a lesson is a conversation. Whatever you add, the conversation stays
at the right and the learner can still speak, type or click to ask.

## Mandatory rules

1. **Use the palette and style helpers in `crates/mnemo-app/src/ui.rs`.** Never write a
   colour inline in a view.
   - Surfaces, darkest first: `STAGE` (the sidebar and the stage), `SIDEBAR_BG` (drawers,
     code), `BG` (page, conversation), `CARD`, `RAISED` (pressed or hovered), `SELECTED` (a
     chosen row or toggle). Depth comes from these steps and a one-pixel line, never from a
     shadow.
   - Words: `TEXT`, `MUTED` (secondary), `FAINT` (hints; still 4.5:1 on a card). Lines:
     `BORDER` (dividers), `LINE` (outline of a control).
   - `ACCENT` is near-white, **a fill only**: the one main button. Text on it is
     `ON_ACCENT`; on any other fill use `ui::on(fill)`.
   - Colour carries meaning, never decoration: `OK`, `LANDED`, `BUSY`, `BAD`, `LINK`, and
     `BLUE` for text selection.
   - `sketch.rs`, `model_view.rs`, `scenes.rs` and `animations.rs` are in the library, which
     can't see `ui.rs`: they keep copies of the stage colours. Change both.
   - Fonts: `ui::BODY` is the default; a weight is `Font { weight, ..ui::BODY }` (never
     `..Font::DEFAULT`, which falls back to a system font). `ui::DISPLAY` is for titles of
     18 px and up only.
   - Sliders take `.style(ui::slider)`; every button takes a style (iced's default is a
     flat box in its own colours).
   - Code shows on `SIDEBAR_BG`: highlight with iced's `Base16Ocean` and map each
     colour through `ui::code_colour` (the file viewer does this; chat code blocks go
     through `chat::PaperCode`, a markdown `Viewer`). Never use iced's dark code block.
   - Button styles: `ui::round(colour, enabled)` (the main button, flat), `ui::chip` (small secondary), `ui::choice(chosen)` and `ui::pill(active)`
     (toggles), `ui::row_button(selected)` (list rows), `ui::icon_button`,
     `ui::quiet_button(active)` (on the stage), `ui::nav_button(active)`
     (a place in the sidebar), `ui::plain_row` (a row between two lines),
     `ui::file_tab(active)`.
   - Containers: `ui::stage` (stage and sidebar), `ui::page` (a page or the conversation),
     `ui::editor_panel` (a card), `ui::sidebar_panel`, `ui::composer_box`. Inputs:
     `ui::filter_input`, `ui::quiet_pick`, `ui::quiet_menu`.
   - Pieces: `ui::icon`, `ui::swatch`, `ui::line`, `ui::count_badge`.
2. **One primary action per area**, in `ACCENT` with `ON_ACCENT` text; everything else is a chip
   or pill. When a choice has a suggested answer (Claude's mark on a palace walk), make the
   suggestion the primary button rather than adding a second accent; the others stay
   chips, so the learner can still pick them. Follow-ups under a chat reply (**I get it**,
   **Explain it another way ▾**) are a chip and a `quiet_pick`, never accent: they sit
   only under the latest finished reply, and a choice sends an ordinary learner message
   (`Message::ChatSuggest`) so the conversation shows what was asked.
3. **Text sizes:** 21 for what Mnemo says on the stage, 30 for a review question, 42 for the home title, 16 for replies, 14 to 15 for cards
   and main buttons, 13 for labels, 12 for small controls and hints. Card titles are
   semibold (`Font { weight: Weight::Semibold, ..ui::BODY }`), page titles 24 in
   `ui::DISPLAY`.
4. **Layout that never breaks at 1440 × 860:** no wrapping in toolbars (`wrapping(None)`
   on button text), right padding beside scrollbars so rows aren't covered, one line per
   axis in inspectors, long paths shortened in status messages.
5. **Every new message goes through `Message` in `main.rs`**, handled in `update`. Views are
   functions `fn view(app: &App) -> Element<'_, Message>` in their own module. Subscriptions
   (`iced::time::every`, `iced::window::frames()`) run only while needed.
6. **Respect Display (You tab).** Text size is the window's `scale_factor`, so fixed sizes
   must still fit at 1.3×. Anything that moves on its own (a loop, a camera glide, a
   transition) checks `app.reduce_motion()` and, when it is on, waits for Play or cuts
   straight to the end state.
7. **Check every change in the running app** (`headless-app-verification` skill) and run
   `cargo fmt`, `cargo clippy --workspace --all-targets` (zero warnings) and
   `cargo test --workspace`.

## Structure

- `main.rs`: `App` state, `Message`, `update`, `view`, `subscription`. The window is three
  parts: the sidebar (`board::rail`, 212 px, places by name), the stage, and the conversation (`chat::panel`,
  `chat::WIDTH` = 400). Before a lesson the conversation is not there yet: `chat::home`
  puts the opening question, the composer and three starters across the window (a review, the first-run welcome
  and a research run use the same place).
- `board.rs`: what is on the board (`board::stage`) and its lesson view: the picture,
  the sentence being said, the step it is on, the chat's pictures along the bottom. A new kind of
  picture in a reply goes in `board::pictures`, `title_of` and `lesson`; in the
  conversation it leaves a one-line `shelf_line` that puts it back. A new page of the app
  is a `Stage` (`board::page`) with a place in the sidebar; a list to pick from is a
  drawer beside the sidebar (past chats, files, You). The board shows one thing and there is
  one drawer: `App::settle` closes the others after any message that opens one, so open
  things by setting their flag and leave the closing to it.
- Anything in the conversation must fit 400 px: a row of lists and buttons that doesn't
  measures its width with `responsive(..).height(Length::Shrink)` and goes onto two lines
  below a threshold (`voice_ui::card`'s list and button, the talk line).
- `chat.rs`: the conversation and the home screen, Markdown replies (`markdown::view` with `markdown_settings()`),
  palace and video cards (a card's settings open inside it, like the video card's
  **Video AI** panel), composer (Enter sends, Shift+Enter new line), suggestions.
- `voice_ui.rs`: the composer's microphone (`mic_button`: a quiet icon that becomes a red
  stop button while listening), the **Talk** key beside it (`talk_button`, in Send's place
  while nothing is typed; **Stop talking** while
  talking), the line above the text while
  listening, writing down or talking (`banner`, `talk_banner`, inside the composer's
  `above` column) and the **Voice input** card above the composer (`card`, with its **Talk
  with Mnemo** part; like the Connect Claude card, only one of the two is open). An app-wide setting gets a card there, opened from a link in the footer.
- `cards.rs`: the memory cards panel (a page on the board, from the sidebar's **Cards**), a card's faces in a review, and the card under a
  reply that made some. A panel with a form keeps its text in one `Form` struct on `App`
  and one wrapped message enum (`Message::Card(FormMsg)`).
- `projects_ui.rs`: the Projects page (list, new-project form, one project's page), the home
  screen's project picker and moving a lesson, with their state in `State` and messages in
  `Msg`. The system's folder and file choosers (`rfd`) answer later: a message that opens one
  returns its `Task` from `projects_ui::task`, before `App::apply`. Open or leave a project
  with `App::switch_project`, never by setting `App::project`: a lesson stays in the
  project it was started in.
- `slash.rs`: the composer's slash commands as a pure list (`slash::matches` over a
  `Ctx`); `chat::slash_menu` draws them inside the composer, above the text.
- Anything that spends the learner's money (paid video clips today) shows its estimate in
  plain words next to the button that starts it ("Charged to your Gemini account: about
  $1.68 for 24 s of video"), says the estimate's price and when it was checked, and starts
  on its own only after the learner has pressed that button once at that price. Show the
  month's estimated total in the feature's settings panel. While paid work runs, show a
  **Cancel** chip (`ui::chip`) in its place that turns into a disabled "Cancelling…" once
  pressed; cancelled is not a failure. A spending limit the learner set is enforced before
  starting, automatic starts included: say why in red on the card and grey out the button.
  Work held back on purpose (a scene waiting for the first one) says why on its own line
  in `MUTED` ("Waits for the first scene, to keep the same look"), never a bare "Queued".
- `engine_run.rs`, `engine_captions.rs`: run panel and caption card. `editor.rs`: engine
  editor. `palace_view.rs`: the memory palace (its own `PalaceMsg` wrapped in
  `Message::Palace`, its own camera and scene, cards over the 3D view). Its `update`
  returns an `Option<WalkReport>` when a recall walk ends, and `main.rs` logs it in
  Activity: a sub-view hands results up as a return value rather than reaching into app
  state. To frame one part instead of the whole scene, set `Viewer::frame_part`;
  to glide there, set `Viewer::camera_move`. Camera animations run on
  `iced::window::frames()` subscribed only while they are under way, and take their
  progress from elapsed time (not frame counts) so slow renderers finish on time.
- Counts on buttons and the sidebar use `ui::count_badge(n)` (a quiet number, "99+" past 99), shown
  only when n > 0; explain them with an iced `tooltip` styled `ui::tooltip_box`. A count
  that changes with the clock needs a slow `iced::time::every` subscription (only while
  something can change) so it redraws while the app is idle.
- System notifications go through `mnemo_app::notify::send` (never a new crate), only when
  the window is not focused (track `window::Event::Focused`/`Unfocused` with
  `iced::event::listen_with`), rate-limited, logged in Activity, and with a visible
  control to turn them off. `sidebar.rs`: Files, Activity, You (what the learner knows and how they learn best) and Part. `viewer.rs`: the 3D shader widget.
- A long sidebar list grouped under headings (the You tab's subjects) uses a header
  button styled `ui::row_button(false)`: `CHEVRON_DOWN` when open and `CHEVRON_RIGHT` when
  folded, the name in `SEMIBOLD`, a short count on the right in `MUTED`, and, if useful, a
  4 px bar of status segments (`Length::FillPortion(n)` each) under it. Folding is
  session state on `App` (a list of folded keys), not saved. Group only when there are
  two or more groups.
- Library code that examples or tests need without the app lives in `lib.rs` modules
  (`animations`, `stroke`, `engine_sound`, `renderer`, `viewer`); app-only views stay in the
  binary.

## iced 0.14 pitfalls already hit

- `Column`/`Row` have no `push_maybe`: use `if let Some(x) = … { col = col.push(x) }`.
- Widget state (a text editor's focus and cursor, a scrollable's offset) is matched by
  position among its parent's children. Pushing something before a stateful widget only
  sometimes (a banner, a menu) moves it and resets that state: the composer lost focus
  whenever the slash menu opened or closed, and the next keys went nowhere. Put the
  optional parts in one wrapper that is always there (the composer's `above` column),
  so the stateful widget keeps its index.
- `Padding` doesn't take `[a, b, c, d]`: use `Padding { top, right, bottom, left }` or
  `[vertical, horizontal]`.
- Closures that capture a loop variable for `on_press` or styles need `move`.
- `canvas` needs the iced `canvas` feature (enabled). Text in a canvas: `canvas::Text` with
  `align_x: text::Alignment`, `align_y: alignment::Vertical`, `size: Pixels`.
- `LineDash` borrows its segments: use a `&'static [f32]` such as `&[4.0, 4.0]`.
- iced's wgpu device allows only two bind groups per pipeline (see `3d-model-quality`).
- `text` and `markdown` can't be selected or copied. To let the learner pick words, show
  the same text in a read-only `text_editor` (perform only actions where
  `!action.is_edit()`) and read `Content::selection()`, as **Select text** under a reply
  does (`chat::select_panel`).
- Hover-only controls: wrap the element in `mouse_area(...).on_enter(..).on_exit(..)` and
  keep a `Space` of the same height when hidden, so the layout doesn't jump.
- Keys that act on what is shown (answer keys): the composer's `text_editor` captures
  every key while focused, so a global `iced::event::listen_with` only sees keys when
  nothing has focus (skip `event::Status::Captured`). For keys that should also work from
  the composer, return `text_editor::Binding::Custom(..)` from its `key_binding` closure,
  only for keys that would act right now and only while it is empty, so typing is never
  eaten. Subscribe the listener only while there is something to act on.
- A small button inside a row that is itself a button (the You tab's history clock in a
  row that opens the lesson): iced's button lets its content handle the press first and
  stops if it was captured, so the inner button acts alone. It still works when the
  outer button is disabled (`on_press_maybe(None)`).
- Focusing an input after a message: give it an id (`text_input(..).id(ID)`,
  `text_editor(..).id(ID)`) and return `iced::widget::operation::focus(ID)` from `update`.
- A large enum variant (e.g. `markdown::Content`) inside a `Vec` triggers clippy's
  `large_enum_variant`: box it.
- Tooltips that follow the pointer over the 3D view: set `track_pointer: true` on the
  `Viewer`; it then sends `ViewerMessage::HoverAt(part, point)` on every move over a part.
  Put the card in a `Stack` layer inside a container padded by the point.
- A card over the 3D view does not stop clicks reaching the view below: wrap it in
  `mouse_area` with an `on_press`, and use `on_enter`/`on_exit` to hide the tooltip while
  the pointer is on the card.
- iced 0.14 can't end a line with "…" (no ellipsis in `iced_core`), so clipping a
  one-line label cuts it mid-letter. For a title beside buttons, use
  `responsive(..).height(Length::Shrink)`, measure with `ui::text_width(s, size, font)`
  (the same text engine that draws it) and shorten with `ui::ellipsize(s, room, width)`;
  when it was shortened, put the whole text in a `tooltip` (see `chat::header_title`).
  `responsive` fills its parent's height unless told `Shrink`, which would stretch a row.
