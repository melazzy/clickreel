# Profile files

Import and Export use the same JSON file on Windows, Mac and Android. All times are in milliseconds.
Anything left out gets its default, except `format`, `version` and each step's `type`.

```json
{
  "format": "clickreel",
  "version": 1,
  "name": "Example",
  "made_on": "windows",
  "mode": "sequence",
  "steps": [
    { "type": "click", "at": { "x": 640, "y": 400 }, "button": "left", "press": "tap", "hold_ms": 2000,
      "repeat": 1, "gap_ms": 100, "delay_ms": 200, "enabled": true, "name": "Charge up" },
    { "type": "drag", "from": { "x": 100, "y": 100 }, "to": { "x": 500, "y": 100 }, "duration_ms": 400 },
    { "type": "scroll", "at": null, "amount": 3, "duration_ms": 200 },
    { "type": "key", "key": "W", "press": "down" },
    { "type": "wait", "delay_ms": 1000 }
  ],
  "start": { "delay_ms": 0, "at_time": "18:30:00" },
  "stop": { "clicks": 100, "loops": null, "after_ms": null },
  "vary": { "timing_pct": 10, "hold_pct": 10, "position_px": 3 }
}
```

- `at: null` means wherever the pointer is. On Android it becomes the middle of the screen.
- `press` is `tap` (press and let go), `down` (keep down) or `up` (let go).
- `delay_ms` is the pause after a step; `gap_ms` is the pause between its repeats.
- A positive scroll `amount` scrolls down.
- `mode` can also be `quick`, with a `quick` object: `kind` (`single`, `double`, `hold`), `button`, `at`,
  `interval_ms`, `hold_ms`, `hold_forever`, `hold_gap_ms`.
- Android can't press keys or keep one thing down while doing another. It skips those steps, but
  keeps them if you export the profile again. It treats every mouse button as a tap.
- Positions are screen positions, so check them after moving a profile to another device.
