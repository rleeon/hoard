/**
 * Hoard's own three models, as `/ai` and the home show them.
 *
 * Every answer here is a real one: these inputs went through the binaries that
 * ship with 2.0 (`crates/hoard-agent/data/*.bin`) on 26-12-2026. Run them again
 * before adding a line or after swapping a model; an invented example would be a
 * promise nobody checked. Proteus's two that shrink are the good case, picked on
 * purpose: many games already compress their saves, and those stay as they are.
 */
/** `from` and `to` are bytes: one real save, before and after the upload. */
export type Verdict = 'save' | 'game' | 'no' | 'same' | { from: number; to: number };
export type AiModel = {
  key: 'saves' | 'process' | 'compress';
  name: string;
  says: { what: string; verdict: Verdict }[];
};

export const AI_MODELS: AiModel[] = [
  {
    key: 'saves',
    name: 'Ariadne',
    says: [
      { what: 'AppData/Roaming/StardewValley/Saves', verdict: 'save' },
      { what: 'AppData/Roaming/Factorio/mods', verdict: 'no' },
      { what: 'Saved Games/CD Projekt Red/Cyberpunk 2077', verdict: 'save' },
      { what: 'AppData/Local/BeamNG.drive/shader_cache', verdict: 'no' }
    ]
  },
  {
    key: 'process',
    name: 'Lynceus',
    says: [
      { what: 'Celeste.exe', verdict: 'game' },
      { what: 'chrome.exe', verdict: 'no' },
      { what: 'eldenring.exe', verdict: 'game' },
      { what: 'blender.exe', verdict: 'no' }
    ]
  },
  {
    key: 'compress',
    name: 'Proteus',
    says: [
      { what: 'Fallout: New Vegas', verdict: { from: 3_068_971, to: 717_467 } },
      { what: 'S.T.A.L.K.E.R. 2', verdict: 'same' },
      { what: 'Fallout 3', verdict: { from: 4_165_685, to: 1_313_927 } },
      { what: 'screenshot.png', verdict: 'same' }
    ]
  }
];
