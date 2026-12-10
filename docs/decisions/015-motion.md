# 015: Motion in the UI

- **Status:** accepted
- **Context:** Everything appeared at once: screens, the streams panel, posters as they
  arrived, the player's controls. The app felt abrupt next to the design.
- **Decision:** a few short animations, all in `src/widgets/motion.rs`, built on GPUI's
  `with_animation` (no new dependency):
  - **Screens** fade in and settle the last 8 px as they open (a new one per screen and
    per title).
  - **The streams panel** slides in from the right when a title opens or a series'
    episode is first picked.
  - **The detail hero** rises into place when the details arrive; **episodes** come in
    one after another (35 ms apart, at most ten steps), afresh for each season.
  - **Images** (posters, Continue watching frames, episode stills) fade in when they
    arrive instead of popping over the placeholder; the backdrop fades more slowly.
  - **Toasts** rise and fade in. **The player's controls**, its fades and the tracks
    panel fade in each time they come back.
  - **Buttons** dim while pressed.
- **Rules:** every animation runs once, when its element first appears, eases out and
  is over in 160 to 450 ms; nothing waits for one. Elements positioned absolutely only
  fade (moving them would need `relative`). Lazy lists (home, streams) do not animate
  their lines, which would replay on every scroll.
- **Not done:** fading things out (GPUI drops an element at once; a fade-out needs it
  kept for a while), and animated hover.
