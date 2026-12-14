// The picture shop's answers for the simulator (`ArtShop.svelte`): the
// Grand Theft Auto games as Steam lists them, with real picture addresses,
// and a few others. The browser cannot ask Steam's store for itself, but it
// can draw what the store serves.
import type { ArtGame, ArtShot } from "../../lib/stores/covers";

const CDN = "https://cdn.cloudflare.steamstatic.com/steam/apps";

const GAMES: { id: number; name: string; shots: string[] }[] = [
  {
    "id": 12170,
    "name": "Grand Theft Auto",
    "shots": []
  },
  {
    "id": 12180,
    "name": "Grand Theft Auto 2",
    "shots": []
  },
  {
    "id": 12100,
    "name": "Grand Theft Auto III",
    "shots": [
      "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/12100/0000003291.1920x1080.jpg",
      "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/12100/0000003292.1920x1080.jpg",
      "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/12100/0000003293.1920x1080.jpg",
      "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/12100/0000003294.1920x1080.jpg",
      "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/12100/0000003295.1920x1080.jpg",
      "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/12100/0000003296.1920x1080.jpg"
    ]
  },
  {
    "id": 1546970,
    "name": "Grand Theft Auto III – The Definitive Edition",
    "shots": [
      "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/1546970/ss_47413745fbfbe027f1e9f0695caaf242e802d4ea.1920x1080.jpg",
      "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/1546970/ss_56f78f530f5bfea0395380ba23cc67cbc0fdc0b0.1920x1080.jpg",
      "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/1546970/ss_6e9a00039b77e086aac76d4a915c274924203ffb.1920x1080.jpg",
      "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/1546970/ss_c4a966ca6957a1a73b9aa5e15b6b6d29bab80222.1920x1080.jpg",
      "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/1546970/ss_b9f06c9611dd13c055fca6d6d0b1d57fe27b2b75.1920x1080.jpg"
    ]
  },
  {
    "id": 12210,
    "name": "Grand Theft Auto IV: The Complete Edition",
    "shots": [
      "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/12210/0000006360.1920x1080.jpg",
      "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/12210/0000006361.1920x1080.jpg",
      "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/12210/0000006362.1920x1080.jpg",
      "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/12210/0000006363.1920x1080.jpg",
      "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/12210/0000006364.1920x1080.jpg",
      "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/12210/0000006365.1920x1080.jpg"
    ]
  },
  {
    "id": 12220,
    "name": "Grand Theft Auto: Episodes from Liberty City",
    "shots": [
      "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/12220/ss_c773daea9ecb59a11e384acbee999e1e19cd8fd9.1920x1080.jpg",
      "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/12220/ss_c213ba34ecd7c38742a516fb8c931c37d869ef44.1920x1080.jpg",
      "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/12220/ss_18af911406ddb3ee80f1fd17ebf6e274bf7efcbc.1920x1080.jpg",
      "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/12220/ss_1c64a2bceb9ffbadda97fc355a2821bc13005f54.1920x1080.jpg"
    ]
  },
  {
    "id": 271590,
    "name": "Grand Theft Auto V Legacy",
    "shots": [
      "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/271590/ss_32aa18ab3175e3002217862dd5917646d298ab6b.1920x1080.jpg",
      "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/271590/ss_2744f112fa060320d191a50e8b3a92441a648a56.1920x1080.jpg",
      "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/271590/ss_da39c16db175f6973770bae6b91d411251763152.1920x1080.jpg",
      "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/271590/ss_bd5db78286be0a7c6b2c62519099a9e27e6b06f3.1920x1080.jpg",
      "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/271590/ss_b1a1cb7959d6a0e6fcb2d06ebf97a66c9055cef3.1920x1080.jpg",
      "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/271590/ss_bc5fc79d3366c837372327717249a4887aa46d63.1920x1080.jpg"
    ]
  },
  {
    "id": 3240220,
    "name": "Grand Theft Auto V Enhanced",
    "shots": [
      "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/3240220/d61184a98c1cf2db2b08b2999c04b0519e3615bb/ss_d61184a98c1cf2db2b08b2999c04b0519e3615bb.1920x1080.jpg",
      "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/3240220/8340fd391012e12be7e4c02e65801a2648a6b60e/ss_8340fd391012e12be7e4c02e65801a2648a6b60e.1920x1080.jpg",
      "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/3240220/f2e70b5823510daa062293ff0b03821e1dee2d37/ss_f2e70b5823510daa062293ff0b03821e1dee2d37.1920x1080.jpg",
      "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/3240220/6959cc5d64cce82cb68a27457cfa46fb4d50f897/ss_6959cc5d64cce82cb68a27457cfa46fb4d50f897.1920x1080.jpg",
      "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/3240220/0231bf16835cd4f6d83523d76aa8d91cb2dfef9b/ss_0231bf16835cd4f6d83523d76aa8d91cb2dfef9b.1920x1080.jpg",
      "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/3240220/60690d0fdbd022ab1527ba6d080d42c1812a0f39/ss_60690d0fdbd022ab1527ba6d080d42c1812a0f39.1920x1080.jpg"
    ]
  },
  {
    "id": 12120,
    "name": "Grand Theft Auto: San Andreas",
    "shots": [
      "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/12120/0000003303.1920x1080.jpg",
      "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/12120/0000003304.1920x1080.jpg",
      "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/12120/0000003305.1920x1080.jpg",
      "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/12120/0000003306.1920x1080.jpg",
      "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/12120/0000003307.1920x1080.jpg",
      "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/12120/0000003308.1920x1080.jpg"
    ]
  },
  {
    "id": 1547000,
    "name": "Grand Theft Auto: San Andreas – The Definitive Edition",
    "shots": [
      "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/1547000/ss_1a8e1aff75d059f19e3bf673ff2183344bbadbb4.1920x1080.jpg",
      "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/1547000/ss_a274e6069b8a242ea37cfdd37b7a2fb01fae9315.1920x1080.jpg",
      "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/1547000/ss_5632eb13385bedc68823e8db8813fddf54acb40d.1920x1080.jpg",
      "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/1547000/ss_89224e9f19e2caee31985f62c6e39e9e67b4f2a4.1920x1080.jpg",
      "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/1547000/ss_2cffd45fcece180581c80eddce5c6361531b8742.1920x1080.jpg"
    ]
  },
  {
    "id": 12110,
    "name": "Grand Theft Auto: Vice City",
    "shots": [
      "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/12110/0000003313.1920x1080.jpg",
      "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/12110/0000003314.1920x1080.jpg",
      "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/12110/0000003315.1920x1080.jpg",
      "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/12110/0000003316.1920x1080.jpg",
      "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/12110/0000003317.1920x1080.jpg",
      "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/12110/0000003318.1920x1080.jpg"
    ]
  },
  {
    "id": 1546990,
    "name": "Grand Theft Auto: Vice City – The Definitive Edition",
    "shots": [
      "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/1546990/ss_778d72865d6f09ba99b43f10c2b29e0537781a85.1920x1080.jpg",
      "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/1546990/ss_df005e43791b1be1d3949b1e4ef3cafb29b6850a.1920x1080.jpg",
      "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/1546990/ss_1159c693feda20830480e5d2ee578d72ad4beee9.1920x1080.jpg",
      "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/1546990/ss_7c88685239031c35df4b6cde7f7163ba0e9ba41b.1920x1080.jpg",
      "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/1546990/ss_1dd957711cfdf03d40ea715a1fa191a976424ec7.1920x1080.jpg"
    ]
  }
];

const OTHERS: { id: number; name: string }[] = [
  { id: 1145360, name: "Hades" },
  { id: 1145350, name: "Hades II" },
  { id: 427520, name: "Factorio" },
  { id: 1245620, name: "ELDEN RING" },
];

const ROMAN: Record<string, string> = { i: "1", ii: "2", iii: "3", iv: "4", v: "5", vi: "6" };
const words = (s: string) =>
  s
    .toLowerCase()
    .split(/[^\p{L}\p{N}]+/u)
    .filter(Boolean)
    .map((w) => ROMAN[w] ?? w);

function art(id: number, name: string, whole: boolean): ArtGame {
  return {
    name,
    appId: id,
    whole,
    coverSmall: `${CDN}/${id}/library_600x900.jpg`,
    cover: `${CDN}/${id}/library_600x900_2x.jpg`,
    hero: `${CDN}/${id}/library_hero.jpg`,
  };
}

/** `gta`, `grand theft auto` and a number, as the service answers them; a
 *  number no game has brings the whole series back. */
export function mockArtSearch(query: string): ArtGame[] {
  const asked = words(query);
  if (asked.length === 0) return [];
  const gta = asked[0] === "gta" || asked.slice(0, 3).join(" ") === "grand theft auto";
  if (gta) {
    const rest = asked.slice(asked[0] === "gta" ? 1 : 3);
    const hits = GAMES.filter((g) => rest.every((w) => words(g.name).includes(w)));
    return hits.length
      ? hits.map((g) => art(g.id, g.name, true))
      : GAMES.map((g) => art(g.id, g.name, false));
  }
  return OTHERS.filter((g) => asked.every((w) => words(g.name).some((n) => n.startsWith(w)))).map((g) =>
    art(g.id, g.name, true),
  );
}

export function mockArtScreenshots(appId: number): ArtShot[] {
  const shots = GAMES.find((g) => g.id === appId)?.shots ?? [];
  return shots.map((full) => ({ full, thumb: full.replace(".1920x1080.", ".600x338.") }));
}
