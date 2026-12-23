// The picture shop's answers for the simulator (`ArtShop.svelte`): the
// Grand Theft Auto games as Steam lists them, with real picture addresses,
// and a few others, Hades and Cyberpunk 2077 with the Microsoft Store's and
// GOG's pictures too (as they answered on 19-12-2026). The browser cannot ask
// the stores for itself, but it can draw what they serve.
import type { ArtGame, ArtPic, ArtShot } from "../../lib/stores/covers";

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
  { id: 1091500, name: "Cyberpunk 2077" },
];

/** The Microsoft Store's and GOG's pictures of some of them, by name. */
const OTHER_STORES: Record<string, { id: string; pictures: ArtPic[] }[]> = {
  "Hades": [
    {
      "id": "microsoft-9P8DL6W0JBB8",
      "pictures": [
        {
          "thumb": "https://store-images.s-microsoft.com/image/apps.48496.14093828725404571.e8c4fd85-da7e-4c33-9a85-c97c9f3eeb38.fde6f3ed-4a08-4bb8-8240-9cd19e049803?w=300&q=80",
          "full": "https://store-images.s-microsoft.com/image/apps.48496.14093828725404571.e8c4fd85-da7e-4c33-9a85-c97c9f3eeb38.fde6f3ed-4a08-4bb8-8240-9cd19e049803",
          "kind": "cover",
          "store": "microsoft",
          "width": 1440,
          "height": 2160
        },
        {
          "thumb": "https://store-images.s-microsoft.com/image/apps.23383.14093828725404571.e8c4fd85-da7e-4c33-9a85-c97c9f3eeb38.d4808fda-8607-464f-91cf-a9228cda620e?w=640&q=80",
          "full": "https://store-images.s-microsoft.com/image/apps.23383.14093828725404571.e8c4fd85-da7e-4c33-9a85-c97c9f3eeb38.d4808fda-8607-464f-91cf-a9228cda620e",
          "kind": "hero",
          "store": "microsoft",
          "width": 3840,
          "height": 2160
        },
        {
          "thumb": "https://store-images.s-microsoft.com/image/apps.42520.14093828725404571.e8c4fd85-da7e-4c33-9a85-c97c9f3eeb38.c9743768-4398-448a-801f-e7212e6c2c43?w=640&q=80",
          "full": "https://store-images.s-microsoft.com/image/apps.42520.14093828725404571.e8c4fd85-da7e-4c33-9a85-c97c9f3eeb38.c9743768-4398-448a-801f-e7212e6c2c43",
          "kind": "shot",
          "store": "microsoft",
          "width": 3840,
          "height": 2160
        },
        {
          "thumb": "https://store-images.s-microsoft.com/image/apps.61921.14093828725404571.e8c4fd85-da7e-4c33-9a85-c97c9f3eeb38.ea6ec690-38fb-4af9-82b2-a4e6be44f3a3?w=640&q=80",
          "full": "https://store-images.s-microsoft.com/image/apps.61921.14093828725404571.e8c4fd85-da7e-4c33-9a85-c97c9f3eeb38.ea6ec690-38fb-4af9-82b2-a4e6be44f3a3",
          "kind": "shot",
          "store": "microsoft",
          "width": 3840,
          "height": 2160
        },
        {
          "thumb": "https://store-images.s-microsoft.com/image/apps.2439.14093828725404571.e8c4fd85-da7e-4c33-9a85-c97c9f3eeb38.ce4a0468-8b95-4d1b-91fc-ed255d058f15?w=640&q=80",
          "full": "https://store-images.s-microsoft.com/image/apps.2439.14093828725404571.e8c4fd85-da7e-4c33-9a85-c97c9f3eeb38.ce4a0468-8b95-4d1b-91fc-ed255d058f15",
          "kind": "shot",
          "store": "microsoft",
          "width": 3840,
          "height": 2160
        },
        {
          "thumb": "https://store-images.s-microsoft.com/image/apps.15600.14093828725404571.e8c4fd85-da7e-4c33-9a85-c97c9f3eeb38.a6284da1-204e-451d-ba6c-c96a376e90ef?w=640&q=80",
          "full": "https://store-images.s-microsoft.com/image/apps.15600.14093828725404571.e8c4fd85-da7e-4c33-9a85-c97c9f3eeb38.a6284da1-204e-451d-ba6c-c96a376e90ef",
          "kind": "shot",
          "store": "microsoft",
          "width": 3840,
          "height": 2160
        }
      ]
    }
  ],
  "Hades II": [
    {
      "id": "microsoft-9PCR3Z2MSM4T",
      "pictures": [
        {
          "thumb": "https://store-images.s-microsoft.com/image/apps.16991.14168713998280490.3bef2b54-b349-4934-b798-3138e1ef4c3c.b84aedda-36ac-44cf-a639-3874a4f72a4d?w=300&q=80",
          "full": "https://store-images.s-microsoft.com/image/apps.16991.14168713998280490.3bef2b54-b349-4934-b798-3138e1ef4c3c.b84aedda-36ac-44cf-a639-3874a4f72a4d",
          "kind": "cover",
          "store": "microsoft",
          "width": 1440,
          "height": 2160
        },
        {
          "thumb": "https://store-images.s-microsoft.com/image/apps.27301.14168713998280490.8d3f0bc6-dc82-4bda-9c1c-76349d5e0ee1.de55aa0c-75b9-4bb1-ab90-9aa06b1ab747?w=640&q=80",
          "full": "https://store-images.s-microsoft.com/image/apps.27301.14168713998280490.8d3f0bc6-dc82-4bda-9c1c-76349d5e0ee1.de55aa0c-75b9-4bb1-ab90-9aa06b1ab747",
          "kind": "hero",
          "store": "microsoft",
          "width": 3840,
          "height": 2160
        },
        {
          "thumb": "https://store-images.s-microsoft.com/image/apps.61868.14168713998280490.d9777972-339b-4018-9662-f20647c86df9.b2fc4598-a323-4c3c-b458-19a98ffdb96b?w=640&q=80",
          "full": "https://store-images.s-microsoft.com/image/apps.61868.14168713998280490.d9777972-339b-4018-9662-f20647c86df9.b2fc4598-a323-4c3c-b458-19a98ffdb96b",
          "kind": "shot",
          "store": "microsoft",
          "width": 3840,
          "height": 2160
        },
        {
          "thumb": "https://store-images.s-microsoft.com/image/apps.15089.14168713998280490.d9777972-339b-4018-9662-f20647c86df9.6f4dda7b-8d3b-44b0-b526-809e9bfd7e61?w=640&q=80",
          "full": "https://store-images.s-microsoft.com/image/apps.15089.14168713998280490.d9777972-339b-4018-9662-f20647c86df9.6f4dda7b-8d3b-44b0-b526-809e9bfd7e61",
          "kind": "shot",
          "store": "microsoft",
          "width": 3840,
          "height": 2160
        },
        {
          "thumb": "https://store-images.s-microsoft.com/image/apps.37741.14168713998280490.d9777972-339b-4018-9662-f20647c86df9.d2e52229-7ef7-4592-adfc-c4b015d0cebe?w=640&q=80",
          "full": "https://store-images.s-microsoft.com/image/apps.37741.14168713998280490.d9777972-339b-4018-9662-f20647c86df9.d2e52229-7ef7-4592-adfc-c4b015d0cebe",
          "kind": "shot",
          "store": "microsoft",
          "width": 3840,
          "height": 2160
        },
        {
          "thumb": "https://store-images.s-microsoft.com/image/apps.16115.14168713998280490.d9777972-339b-4018-9662-f20647c86df9.2f759d43-d8a3-47f9-96f4-6e2396a1c838?w=640&q=80",
          "full": "https://store-images.s-microsoft.com/image/apps.16115.14168713998280490.d9777972-339b-4018-9662-f20647c86df9.2f759d43-d8a3-47f9-96f4-6e2396a1c838",
          "kind": "shot",
          "store": "microsoft",
          "width": 3840,
          "height": 2160
        }
      ]
    }
  ],
  "Cyberpunk 2077": [
    {
      "id": "microsoft-BX3M8L83BBRW",
      "pictures": [
        {
          "thumb": "https://store-images.s-microsoft.com/image/apps.47379.63407868131364914.bcaa868c-407e-42c2-baeb-48a3c9f29b54.89bb995b-b066-4a53-9fe4-0260ce07e894?w=300&q=80",
          "full": "https://store-images.s-microsoft.com/image/apps.47379.63407868131364914.bcaa868c-407e-42c2-baeb-48a3c9f29b54.89bb995b-b066-4a53-9fe4-0260ce07e894",
          "kind": "cover",
          "store": "microsoft",
          "width": 1440,
          "height": 2160
        },
        {
          "thumb": "https://store-images.s-microsoft.com/image/apps.34838.63407868131364914.bcaa868c-407e-42c2-baeb-48a3c9f29b54.1463028d-79fa-46e5-9fc2-63203992a4dc?w=640&q=80",
          "full": "https://store-images.s-microsoft.com/image/apps.34838.63407868131364914.bcaa868c-407e-42c2-baeb-48a3c9f29b54.1463028d-79fa-46e5-9fc2-63203992a4dc",
          "kind": "hero",
          "store": "microsoft",
          "width": 3840,
          "height": 2160
        },
        {
          "thumb": "https://store-images.s-microsoft.com/image/apps.25261.63407868131364914.bcaa868c-407e-42c2-baeb-48a3c9f29b54.5ddcc481-c473-4243-8683-cd7f239a7b4f?w=640&q=80",
          "full": "https://store-images.s-microsoft.com/image/apps.25261.63407868131364914.bcaa868c-407e-42c2-baeb-48a3c9f29b54.5ddcc481-c473-4243-8683-cd7f239a7b4f",
          "kind": "shot",
          "store": "microsoft",
          "width": 3840,
          "height": 2160
        },
        {
          "thumb": "https://store-images.s-microsoft.com/image/apps.17805.63407868131364914.bcaa868c-407e-42c2-baeb-48a3c9f29b54.b12a86b0-82ad-4c6f-a246-5700d44bdaf5?w=640&q=80",
          "full": "https://store-images.s-microsoft.com/image/apps.17805.63407868131364914.bcaa868c-407e-42c2-baeb-48a3c9f29b54.b12a86b0-82ad-4c6f-a246-5700d44bdaf5",
          "kind": "shot",
          "store": "microsoft",
          "width": 3840,
          "height": 2160
        },
        {
          "thumb": "https://store-images.s-microsoft.com/image/apps.13625.63407868131364914.bcaa868c-407e-42c2-baeb-48a3c9f29b54.9b615df6-89cf-4cf3-bf5e-c5407367c98a?w=640&q=80",
          "full": "https://store-images.s-microsoft.com/image/apps.13625.63407868131364914.bcaa868c-407e-42c2-baeb-48a3c9f29b54.9b615df6-89cf-4cf3-bf5e-c5407367c98a",
          "kind": "shot",
          "store": "microsoft",
          "width": 3840,
          "height": 2160
        },
        {
          "thumb": "https://store-images.s-microsoft.com/image/apps.40064.63407868131364914.bcaa868c-407e-42c2-baeb-48a3c9f29b54.01ade567-d4f4-42e6-99a1-73771a3c4899?w=640&q=80",
          "full": "https://store-images.s-microsoft.com/image/apps.40064.63407868131364914.bcaa868c-407e-42c2-baeb-48a3c9f29b54.01ade567-d4f4-42e6-99a1-73771a3c4899",
          "kind": "shot",
          "store": "microsoft",
          "width": 3840,
          "height": 2160
        }
      ]
    },
    {
      "id": "gog-2093619782",
      "pictures": [
        {
          "thumb": "https://images.gog-statics.com/95092abc6bf9e143242b9c5400aa09cb681962c73439c8ebc436aaebcd73b5ea.jpg",
          "full": "https://images.gog-statics.com/95092abc6bf9e143242b9c5400aa09cb681962c73439c8ebc436aaebcd73b5ea.jpg",
          "kind": "cover",
          "store": "gog"
        },
        {
          "thumb": "https://images.gog-statics.com/b17f4cd9fb517ee48cebbf8fb6ab71482529194105c6b849c20bdaec2a06d349_product_card_v2_mobile_slider_639.jpg",
          "full": "https://images.gog-statics.com/b17f4cd9fb517ee48cebbf8fb6ab71482529194105c6b849c20bdaec2a06d349.jpg",
          "kind": "hero",
          "store": "gog"
        },
        {
          "thumb": "https://images.gog-statics.com/06ec2f91e7f4a4b372c947307da3a6814b1c190be3fc1f4535ed9c2049c13dae_ggvgm.jpg",
          "full": "https://images.gog-statics.com/06ec2f91e7f4a4b372c947307da3a6814b1c190be3fc1f4535ed9c2049c13dae.jpg",
          "kind": "shot",
          "store": "gog"
        },
        {
          "thumb": "https://images.gog-statics.com/1b6963d25e96ca334bd3a2f85cb2899c252403b63d84e65835427d4df4ddb86a_ggvgm.jpg",
          "full": "https://images.gog-statics.com/1b6963d25e96ca334bd3a2f85cb2899c252403b63d84e65835427d4df4ddb86a.jpg",
          "kind": "shot",
          "store": "gog"
        },
        {
          "thumb": "https://images.gog-statics.com/8e558ade20ae8710c765d65f30fa549000eccb7491504425c568ceea844755bf_ggvgm.jpg",
          "full": "https://images.gog-statics.com/8e558ade20ae8710c765d65f30fa549000eccb7491504425c568ceea844755bf.jpg",
          "kind": "shot",
          "store": "gog"
        },
        {
          "thumb": "https://images.gog-statics.com/40f995ffffa8f902b740990e01b51d8252aa232ba171c7ddc008c076d779ee7e_ggvgm.jpg",
          "full": "https://images.gog-statics.com/40f995ffffa8f902b740990e01b51d8252aa232ba171c7ddc008c076d779ee7e.jpg",
          "kind": "shot",
          "store": "gog"
        }
      ]
    }
  ]
};

/** Steam's screenshots of the games beyond Grand Theft Auto. */
const MORE_SHOTS: Record<number, string[]> = {
  "1145360": [
    "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/1145360/ss_c0fed447426b69981cf1721756acf75369801b31.1920x1080.jpg?t=1758127023",
    "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/1145360/ss_8a9f0953e8a014bd3df2789c2835cb787cd3764d.1920x1080.jpg?t=1758127023",
    "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/1145360/ss_68300459a8c3daacb2ec687adcdbf4442fcc4f47.1920x1080.jpg?t=1758127023",
    "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/1145360/ss_bcb499a0dd001f4101823f99ec5094d2872ba6ee.1920x1080.jpg?t=1758127023"
  ],
  "1145350": [
    "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/1145350/ss_ef0f63061d0a0a9a7e46f3b84f125d25330e8f19.1920x1080.jpg?t=1779901265",
    "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/1145350/ss_f28befd916e59b8bf0a8a801b8a498b8adaa01eb.1920x1080.jpg?t=1779901265",
    "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/1145350/ss_b88cb7b48a86f07a7288bf37141f6558279f9bfc.1920x1080.jpg?t=1779901265",
    "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/1145350/ss_c8d2b18451a2cc4d5b4fdd78ed84a5e64e051eac.1920x1080.jpg?t=1779901265"
  ],
  "1091500": [
    "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/1091500/ss_2f649b68d579bf87011487d29bc4ccbfdd97d34f.1920x1080.jpg?t=1794474878",
    "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/1091500/900f9bda156599fcd235f08ffb64667f9baa1afe/ss_900f9bda156599fcd235f08ffb64667f9baa1afe.1920x1080.jpg?t=1794474878",
    "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/1091500/f678ed77c2fe7060ac9c64e32e1472e3ec3ab7dc/ss_f678ed77c2fe7060ac9c64e32e1472e3ec3ab7dc.1920x1080.jpg?t=1794474878",
    "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/1091500/0ed9487e305983d60646ba163a3d8970efb6b347/ss_0ed9487e305983d60646ba163a3d8970efb6b347.1920x1080.jpg?t=1794474878"
  ]
};

const ROMAN: Record<string, string> = { i: "1", ii: "2", iii: "3", iv: "4", v: "5", vi: "6" };
const words = (s: string) =>
  s
    .toLowerCase()
    .split(/[^\p{L}\p{N}]+/u)
    .filter(Boolean)
    .map((w) => ROMAN[w] ?? w);

function art(id: number, name: string, whole: boolean): ArtGame {
  const hero = `${CDN}/${id}/library_hero.jpg`;
  return {
    name,
    id: `steam-${id}`,
    appId: id,
    whole,
    pictures: [
      { thumb: `${CDN}/${id}/library_600x900.jpg`, full: `${CDN}/${id}/library_600x900_2x.jpg`, kind: "cover", store: "steam" },
      { thumb: hero, full: hero, kind: "hero", store: "steam" },
      ...(OTHER_STORES[name] ?? []).flatMap((g) => g.pictures),
    ],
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
  const shots = GAMES.find((g) => g.id === appId)?.shots ?? MORE_SHOTS[appId] ?? [];
  return shots.map((full) => ({ full, thumb: full.replace(".1920x1080.", ".600x338.") }));
}

/** A picture's size, as the app reads it from its first bytes: here, by
 *  loading it. */
export function mockArtSize(url: string): Promise<[number, number] | null> {
  return new Promise((done) => {
    const img = new Image();
    img.onload = () => done([img.naturalWidth, img.naturalHeight]);
    img.onerror = () => done(null);
    img.src = url;
  });
}
