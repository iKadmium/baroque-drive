# Baroque Arpeggiator

A MIDI-only effect turns held notes into a repeating polyphonic piano roll.
Consume note input, pass other MIDI through and inherit each source velocity.
Save the pattern and controls in plugin state.

## 1. Sequencing engine

- Use 1-64 steps (16 initially) and 1-16 independent key lanes (8 initially).
  Start with one event on key 1, step 1, length 1, octave 0.
  Sort held pitches ascending. Key 1 always plays the lowest.
- Missing keys either rest or cycle through the chord one octave higher
  per pass (default). Each event adds -4 to +4 octaves.
- Stacked events form chords. Length includes ties. Apply gate (1-100%,
  default 90%) only to the last step. An eight-step event at 50% sounds
  for 7.5 steps. Never tie across the loop.
- Sync to whole through 64th notes in powers of two, initially 1/16.
  Triplet multiplies duration by 2/3. Use the grid for dotted rhythms.
- Retrigger (default) starts on the transition from silence to held keys.
  Host sync follows song position. Immediately retarget sounding lanes on
  chord changes without restarting. Silence all outputs on final release.
  Retrigger a repeated output pitch but keep it sounding until its last
  owner ends. Test timing across buffers, seeks and chord changes.

## 2. Editor and state

Use fixed-size cells with scrolling in a resizable editor. Key 1 goes at
the bottom. Show playback and paste positions separately. Preserve hidden
events when shrinking either dimension and clip playback to active bounds.
Same-lane writes split overlapping events and preserve both outside tails.

- Select by default. Double-click creates or deletes. Hold the second click
  and drag to draw length. Drag right edges to resize. Drag events to move,
  Ctrl-drag to duplicate. Drag empty space for a marquee, Ctrl-click to
  toggle and Shift-click for ranges. Click empty space to set insertion.
- Fill previews a rectangle then writes independent one-step events.
  Erase removes touched events. Record one undo operation per gesture.
- Inspect key, octave and length. Support bulk changes and mixed values.
  Arrows move by step or lane. Shift with up/down adjusts octave.
- Clear, select all, cut, copy, paste, delete, deselect, undo and redo
  use standard shortcuts. Preserve relative spacing on paste, select the
  result and advance insertion by the copied span.

## 3. Integration and release

Register CLAP and VST3 builds and verify both workflows. Add factory
patterns separately from the one-cell default. Test MIDI routing into an
instrument, state recall, transport discontinuities and note cleanup.
Follow AGENTS.md for layout, DPI, live resize and Windows release checks.
