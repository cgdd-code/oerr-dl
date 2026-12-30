// Erzeugt von src-tauri/src/commands/contract.rs, nicht von Hand ändern.
import type { AppSettings, EnqueueOutcome, Filter, HistoryView, HlsMode, MethodInfo, ProbeProgress, ProgressEvent, QueueEvent, QueueView, ResolveOutcome, ResultsView, SavedSearch, SearchProgress, Slowdown, Sort, VariantOverview, Watch, WatchEvent } from './api'

export const results: ResultsView = {
  "items": [
    {
      "id": "voll",
      "provider": "arte",
      "sender": "ARTE",
      "topic": "Serie",
      "title": "Titel (S01/E02)",
      "episodeTitle": "Titel",
      "isSeries": true,
      "episode": {
        "season": 1,
        "episode": 2,
        "episodeEnd": 3,
        "seasonSource": "api",
        "episodeSource": "parsed"
      },
      "description": "",
      "pageUrl": "",
      "broadcast": "2026-12-01T20:15:00",
      "durationSecs": 2700,
      "availableUntil": "2026-12-01T20:15:00",
      "variants": [
        {
          "language": "deu",
          "kind": "normal",
          "quality": "low",
          "height": 720,
          "url": "https://example.org/a.mp4",
          "format": "mp4"
        },
        {
          "language": "deu",
          "kind": "audioDescription",
          "quality": "normal",
          "height": 720,
          "url": "https://example.org/a.mp4",
          "format": "hls"
        },
        {
          "language": "deu",
          "kind": "signLanguage",
          "quality": "hd",
          "height": 720,
          "url": "https://example.org/a.mp4",
          "format": "ytdlp"
        },
        {
          "language": "deu",
          "kind": "originalVersion",
          "quality": "fhd",
          "height": 720,
          "url": "https://example.org/a.mp4",
          "format": "mp4"
        },
        {
          "language": "deu",
          "kind": "clearSpeech",
          "quality": "uhd",
          "height": 720,
          "url": "https://example.org/a.mp4",
          "format": "mp4"
        }
      ],
      "subtitles": [
        {
          "language": "deu",
          "url": "https://example.org/a.vtt"
        }
      ],
      "isTrailer": false,
      "meta": {
        "imageUrl": "https://example.org/a.jpg",
        "genre": "Serie",
        "ageRating": 12,
        "seriesDescription": "a"
      },
      "restriction": {
        "kind": "age",
        "age": 16,
        "blocked": false
      },
      "fileName": "S01E02-E03 - Serie - Titel.mp4",
      "bestQuality": "uhd",
      "downloaded": false,
      "fileMissing": false,
      "alsoFrom": [],
      "blockedUntil": null
    },
    {
      "id": "leer",
      "provider": "arte",
      "sender": "ARTE",
      "topic": "",
      "title": "x",
      "episodeTitle": null,
      "isSeries": false,
      "episode": {
        "season": null,
        "episode": null,
        "episodeEnd": null,
        "seasonSource": null,
        "episodeSource": null
      },
      "description": "",
      "pageUrl": "",
      "broadcast": null,
      "durationSecs": null,
      "availableUntil": null,
      "variants": [],
      "subtitles": [],
      "isTrailer": false,
      "meta": {
        "imageUrl": null,
        "genre": null,
        "ageRating": null,
        "seriesDescription": null
      },
      "restriction": {
        "kind": "region"
      },
      "fileName": "x.mp4",
      "bestQuality": null,
      "downloaded": false,
      "fileMissing": false,
      "alsoFrom": [],
      "blockedUntil": null
    }
  ],
  "total": 2,
  "facets": {
    "senders": [
      [
        "ARTE",
        2
      ]
    ],
    "series": [
      [
        "Serie",
        1
      ]
    ],
    "seasons": [
      [
        1,
        1
      ]
    ],
    "qualities": [
      [
        "uhd",
        1
      ]
    ]
  },
  "groups": [
    {
      "name": "Serie",
      "sender": "ARTE",
      "seasons": [
        {
          "season": 1,
          "itemIds": [
            "voll"
          ]
        }
      ]
    },
    {
      "name": "x",
      "sender": "ARTE",
      "seasons": [
        {
          "season": null,
          "itemIds": [
            "leer"
          ]
        }
      ]
    }
  ],
  "merged": 0,
  "hlsHidden": false,
  "hlsOnly": 0,
  "seasons": {
    "known": [],
    "missing": [],
    "complete": [],
    "tooMany": false
  },
  "invalidText": false
}

export const settings: AppSettings = {
  "downloadDir": "",
  "naming": {
    "seriesTemplate": "{sxxeyy} - {series} - {title}",
    "defaultTemplate": "{topic} - {title} ({date})",
    "folderTemplate": null,
    "seasonFallback": {
      "mode": "default",
      "season": 1
    },
    "maxComponentBytes": 255
  },
  "queue": {
    "maxParallel": 3,
    "maxRetries": 3,
    "ffmpeg": null,
    "maxHeight": null,
    "convertSubtitles": true,
    "parallelConvert": true,
    "maxRate": null,
    "schedule": null
  },
  "variant": {
    "kind": "normal",
    "languages": [
      "deu",
      "de"
    ],
    "maxQuality": null
  },
  "downloadSubtitles": false,
  "hls": "fallback",
  "convert": {
    "method": null,
    "container": "mkv"
  },
  "waitForRelease": false,
  "ytdlp": false,
  "folders": {
    "subfolders": true,
    "perFile": false
  },
  "notify": true
}

export const settingsFilled: AppSettings = {
  "downloadDir": "",
  "naming": {
    "seriesTemplate": "{sxxeyy} - {series} - {title}",
    "defaultTemplate": "{topic} - {title} ({date})",
    "folderTemplate": "{series}",
    "seasonFallback": {
      "mode": "episodeOnly"
    },
    "maxComponentBytes": 255
  },
  "queue": {
    "maxParallel": 3,
    "maxRetries": 3,
    "ffmpeg": "/ffmpeg",
    "maxHeight": 720,
    "convertSubtitles": true,
    "parallelConvert": true,
    "maxRate": 1,
    "schedule": {
      "from": 1320,
      "to": 360,
      "outsideRate": 1
    }
  },
  "variant": {
    "kind": "normal",
    "languages": [
      "deu",
      "de"
    ],
    "maxQuality": "hd"
  },
  "downloadSubtitles": false,
  "hls": "fallback",
  "convert": {
    "method": null,
    "container": "mp4"
  },
  "waitForRelease": false,
  "ytdlp": false,
  "folders": {
    "subfolders": true,
    "perFile": false
  },
  "notify": true
}

export const hlsModes: HlsMode[] = [
  "never",
  "fallback",
  "always"
]

export const filter: Filter = {
  "text": "",
  "senders": [],
  "series": [],
  "seasons": [],
  "episodeFrom": null,
  "episodeTo": null,
  "dateFrom": null,
  "dateTo": null,
  "minDurationSecs": null,
  "maxDurationSecs": null,
  "minQuality": null,
  "maxQuality": null,
  "subtitlesOnly": false,
  "seriesOnly": false,
  "includeTrailers": false,
  "showDuplicates": false,
  "variantKinds": [],
  "excludeIds": []
}

export const saved: SavedSearch = {
  "id": "a",
  "name": "a",
  "query": "a",
  "providers": [
    "ard",
    "zdf",
    "arte",
    "dreisat",
    "dw",
    "srf",
    "ytdlp",
    "filmliste"
  ],
  "filter": {
    "text": "a",
    "senders": [
      "ZDF"
    ],
    "series": [],
    "seasons": [
      1
    ],
    "episodeFrom": null,
    "episodeTo": null,
    "dateFrom": "2026-12-01",
    "dateTo": null,
    "minDurationSecs": null,
    "maxDurationSecs": null,
    "minQuality": "low",
    "maxQuality": null,
    "subtitlesOnly": false,
    "seriesOnly": false,
    "includeTrailers": false,
    "showDuplicates": false,
    "variantKinds": [
      "normal"
    ],
    "excludeIds": []
  },
  "watch": "off"
}

export const watches: Watch[] = [
  "off",
  "notify",
  "enqueue"
]

export const watchEvent: WatchEvent = {
  "status": [
    {
      "id": "a",
      "checkedAt": 1,
      "error": "a",
      "news": [
        "a"
      ]
    }
  ],
  "message": "a"
}

export const history: HistoryView = {
  "rows": [
    {
      "itemId": "a",
      "title": "a",
      "file": "/V/a.mp4",
      "finishedAt": 1,
      "topic": "a",
      "sender": "ZDF",
      "pageUrl": "a",
      "missing": true
    }
  ],
  "total": 1
}

export const sort: Sort = {
  "key": "episode",
  "descending": true
}

export const searchProgress: SearchProgress = {
  "request": 1,
  "outcome": {
    "provider": "zdf",
    "count": 1,
    "total": 1,
    "nextPage": "2",
    "collections": [
      {
        "provider": "zdf",
        "title": "a",
        "url": "a",
        "rank": 0
      }
    ],
    "ageSecs": 1,
    "error": "a"
  }
}

export const resolved: ResolveOutcome = {
  "provider": "zdf",
  "title": "a",
  "count": 1,
  "ageSecs": null,
  "seasons": [
    {
      "number": 1,
      "title": "a",
      "episodeCount": 1
    }
  ]
}

export const slowdown: Slowdown = {
  "provider": "zdf",
  "waitSecs": 1
}

export const variants: VariantOverview = {
  "common": [
    {
      "format": "mp4",
      "kind": "normal",
      "language": "deu",
      "quality": "low",
      "minHeight": 720,
      "maxHeight": 720,
      "totalSize": 1,
      "uncertain": false,
      "choices": [
        {
          "itemId": "voll",
          "variantId": "Mp4|Normal|deu|Low|720"
        }
      ]
    },
    {
      "format": "hls",
      "kind": "audioDescription",
      "language": "deu",
      "quality": "normal",
      "minHeight": 720,
      "maxHeight": 720,
      "totalSize": 1,
      "uncertain": true,
      "choices": [
        {
          "itemId": "voll",
          "variantId": "Hls|AudioDescription|deu|Normal|720"
        }
      ]
    },
    {
      "format": "ytdlp",
      "kind": "signLanguage",
      "language": "deu",
      "quality": "hd",
      "minHeight": 720,
      "maxHeight": 720,
      "totalSize": 1,
      "uncertain": true,
      "choices": [
        {
          "itemId": "voll",
          "variantId": "Ytdlp|SignLanguage|deu|Hd|720"
        }
      ]
    }
  ],
  "columns": [
    {
      "id": "Mp4|Normal|deu|Low|720",
      "format": "mp4",
      "kind": "normal",
      "language": "deu",
      "quality": "low",
      "height": 720,
      "count": 1
    },
    {
      "id": "Hls|AudioDescription|deu|Normal|720",
      "format": "hls",
      "kind": "audioDescription",
      "language": "deu",
      "quality": "normal",
      "height": 720,
      "count": 1
    },
    {
      "id": "Ytdlp|SignLanguage|deu|Hd|720",
      "format": "ytdlp",
      "kind": "signLanguage",
      "language": "deu",
      "quality": "hd",
      "height": 720,
      "count": 1
    }
  ],
  "rows": [
    {
      "itemId": "voll",
      "cells": [
        {
          "variantId": "Mp4|Normal|deu|Low|720",
          "size": 1,
          "status": "available"
        },
        {
          "variantId": "Hls|AudioDescription|deu|Normal|720",
          "size": 1,
          "status": "unknown"
        },
        {
          "variantId": "Ytdlp|SignLanguage|deu|Hd|720",
          "size": 1,
          "status": "unavailable"
        }
      ],
      "preferred": "Mp4|Normal|deu|Low|720"
    }
  ]
}

export const probe: ProbeProgress = {
  "request": 1,
  "done": 1,
  "total": 2
}

export const enqueued: EnqueueOutcome = {
  "ids": [
    1
  ],
  "skipped": [
    "a"
  ],
  "already": [
    "a"
  ],
  "blocked": [
    {
      "itemId": "a",
      "title": "a",
      "age": 16,
      "until": 1
    }
  ]
}

export const queue: QueueView = {
  "jobs": [
    {
      "id": 1,
      "spec": {
        "item": {
          "id": "voll",
          "provider": "arte",
          "sender": "ARTE",
          "topic": "Serie",
          "title": "Titel (S01/E02)",
          "episodeTitle": "Titel",
          "isSeries": true,
          "episode": {
            "season": 1,
            "episode": 2,
            "episodeEnd": 3,
            "seasonSource": "api",
            "episodeSource": "parsed"
          },
          "description": "",
          "pageUrl": "",
          "broadcast": "2026-12-01T20:15:00",
          "durationSecs": 2700,
          "availableUntil": "2026-12-01T20:15:00",
          "variants": [
            {
              "language": "deu",
              "kind": "normal",
              "quality": "low",
              "height": 720,
              "url": "https://example.org/a.mp4",
              "format": "mp4"
            },
            {
              "language": "deu",
              "kind": "audioDescription",
              "quality": "normal",
              "height": 720,
              "url": "https://example.org/a.mp4",
              "format": "hls"
            },
            {
              "language": "deu",
              "kind": "signLanguage",
              "quality": "hd",
              "height": 720,
              "url": "https://example.org/a.mp4",
              "format": "ytdlp"
            },
            {
              "language": "deu",
              "kind": "originalVersion",
              "quality": "fhd",
              "height": 720,
              "url": "https://example.org/a.mp4",
              "format": "mp4"
            },
            {
              "language": "deu",
              "kind": "clearSpeech",
              "quality": "uhd",
              "height": 720,
              "url": "https://example.org/a.mp4",
              "format": "mp4"
            }
          ],
          "subtitles": [
            {
              "language": "deu",
              "url": "https://example.org/a.vtt"
            }
          ],
          "isTrailer": false,
          "meta": {
            "imageUrl": "https://example.org/a.jpg",
            "genre": "Serie",
            "ageRating": 12,
            "seriesDescription": "a"
          },
          "restriction": {
            "kind": "age",
            "age": 16,
            "blocked": false
          }
        },
        "variant": {
          "language": "deu",
          "kind": "normal",
          "quality": "low",
          "height": 720,
          "url": "https://example.org/a.mp4",
          "format": "mp4"
        },
        "target": "/V/a.mp4",
        "subtitle": {
          "language": "deu",
          "url": "https://example.org/a.vtt"
        },
        "maxHeight": 720,
        "convert": {
          "method": "av1",
          "container": "mkv"
        },
        "wantSubtitle": true,
        "newDirs": [
          "/V/Serie"
        ]
      },
      "state": "queued",
      "progress": {
        "downloaded": 0,
        "total": null,
        "fraction": null,
        "bytesPerSec": 0.0
      },
      "attempts": 0,
      "originalSize": 1,
      "retryAt": 1,
      "lastError": {
        "kind": "ffmpegMissing"
      },
      "faults": 0,
      "notBefore": 1,
      "started": false
    },
    {
      "id": 2,
      "spec": {
        "item": {
          "id": "voll",
          "provider": "arte",
          "sender": "ARTE",
          "topic": "Serie",
          "title": "Titel (S01/E02)",
          "episodeTitle": "Titel",
          "isSeries": true,
          "episode": {
            "season": 1,
            "episode": 2,
            "episodeEnd": 3,
            "seasonSource": "api",
            "episodeSource": "parsed"
          },
          "description": "",
          "pageUrl": "",
          "broadcast": "2026-12-01T20:15:00",
          "durationSecs": 2700,
          "availableUntil": "2026-12-01T20:15:00",
          "variants": [
            {
              "language": "deu",
              "kind": "normal",
              "quality": "low",
              "height": 720,
              "url": "https://example.org/a.mp4",
              "format": "mp4"
            },
            {
              "language": "deu",
              "kind": "audioDescription",
              "quality": "normal",
              "height": 720,
              "url": "https://example.org/a.mp4",
              "format": "hls"
            },
            {
              "language": "deu",
              "kind": "signLanguage",
              "quality": "hd",
              "height": 720,
              "url": "https://example.org/a.mp4",
              "format": "ytdlp"
            },
            {
              "language": "deu",
              "kind": "originalVersion",
              "quality": "fhd",
              "height": 720,
              "url": "https://example.org/a.mp4",
              "format": "mp4"
            },
            {
              "language": "deu",
              "kind": "clearSpeech",
              "quality": "uhd",
              "height": 720,
              "url": "https://example.org/a.mp4",
              "format": "mp4"
            }
          ],
          "subtitles": [
            {
              "language": "deu",
              "url": "https://example.org/a.vtt"
            }
          ],
          "isTrailer": false,
          "meta": {
            "imageUrl": "https://example.org/a.jpg",
            "genre": "Serie",
            "ageRating": 12,
            "seriesDescription": "a"
          },
          "restriction": {
            "kind": "age",
            "age": 16,
            "blocked": false
          }
        },
        "variant": {
          "language": "deu",
          "kind": "normal",
          "quality": "low",
          "height": 720,
          "url": "https://example.org/a.mp4",
          "format": "mp4"
        },
        "target": "/V/a.mp4",
        "subtitle": {
          "language": "deu",
          "url": "https://example.org/a.vtt"
        },
        "maxHeight": 720,
        "convert": {
          "method": "av1",
          "container": "mkv"
        },
        "wantSubtitle": true,
        "newDirs": [
          "/V/Serie"
        ]
      },
      "state": "running",
      "progress": {
        "downloaded": 0,
        "total": null,
        "fraction": null,
        "bytesPerSec": 0.0
      },
      "attempts": 0,
      "originalSize": 1,
      "retryAt": 1,
      "lastError": {
        "kind": "ffmpegMissing"
      },
      "faults": 0,
      "notBefore": 1,
      "started": false
    },
    {
      "id": 3,
      "spec": {
        "item": {
          "id": "voll",
          "provider": "arte",
          "sender": "ARTE",
          "topic": "Serie",
          "title": "Titel (S01/E02)",
          "episodeTitle": "Titel",
          "isSeries": true,
          "episode": {
            "season": 1,
            "episode": 2,
            "episodeEnd": 3,
            "seasonSource": "api",
            "episodeSource": "parsed"
          },
          "description": "",
          "pageUrl": "",
          "broadcast": "2026-12-01T20:15:00",
          "durationSecs": 2700,
          "availableUntil": "2026-12-01T20:15:00",
          "variants": [
            {
              "language": "deu",
              "kind": "normal",
              "quality": "low",
              "height": 720,
              "url": "https://example.org/a.mp4",
              "format": "mp4"
            },
            {
              "language": "deu",
              "kind": "audioDescription",
              "quality": "normal",
              "height": 720,
              "url": "https://example.org/a.mp4",
              "format": "hls"
            },
            {
              "language": "deu",
              "kind": "signLanguage",
              "quality": "hd",
              "height": 720,
              "url": "https://example.org/a.mp4",
              "format": "ytdlp"
            },
            {
              "language": "deu",
              "kind": "originalVersion",
              "quality": "fhd",
              "height": 720,
              "url": "https://example.org/a.mp4",
              "format": "mp4"
            },
            {
              "language": "deu",
              "kind": "clearSpeech",
              "quality": "uhd",
              "height": 720,
              "url": "https://example.org/a.mp4",
              "format": "mp4"
            }
          ],
          "subtitles": [
            {
              "language": "deu",
              "url": "https://example.org/a.vtt"
            }
          ],
          "isTrailer": false,
          "meta": {
            "imageUrl": "https://example.org/a.jpg",
            "genre": "Serie",
            "ageRating": 12,
            "seriesDescription": "a"
          },
          "restriction": {
            "kind": "age",
            "age": 16,
            "blocked": false
          }
        },
        "variant": {
          "language": "deu",
          "kind": "normal",
          "quality": "low",
          "height": 720,
          "url": "https://example.org/a.mp4",
          "format": "mp4"
        },
        "target": "/V/a.mp4",
        "subtitle": {
          "language": "deu",
          "url": "https://example.org/a.vtt"
        },
        "maxHeight": 720,
        "convert": {
          "method": "av1",
          "container": "mkv"
        },
        "wantSubtitle": true,
        "newDirs": [
          "/V/Serie"
        ]
      },
      "state": "waitingConvert",
      "progress": {
        "downloaded": 0,
        "total": null,
        "fraction": null,
        "bytesPerSec": 0.0
      },
      "attempts": 0,
      "originalSize": 1,
      "retryAt": 1,
      "lastError": {
        "kind": "ffmpegMissing"
      },
      "faults": 0,
      "notBefore": 1,
      "started": false
    },
    {
      "id": 4,
      "spec": {
        "item": {
          "id": "voll",
          "provider": "arte",
          "sender": "ARTE",
          "topic": "Serie",
          "title": "Titel (S01/E02)",
          "episodeTitle": "Titel",
          "isSeries": true,
          "episode": {
            "season": 1,
            "episode": 2,
            "episodeEnd": 3,
            "seasonSource": "api",
            "episodeSource": "parsed"
          },
          "description": "",
          "pageUrl": "",
          "broadcast": "2026-12-01T20:15:00",
          "durationSecs": 2700,
          "availableUntil": "2026-12-01T20:15:00",
          "variants": [
            {
              "language": "deu",
              "kind": "normal",
              "quality": "low",
              "height": 720,
              "url": "https://example.org/a.mp4",
              "format": "mp4"
            },
            {
              "language": "deu",
              "kind": "audioDescription",
              "quality": "normal",
              "height": 720,
              "url": "https://example.org/a.mp4",
              "format": "hls"
            },
            {
              "language": "deu",
              "kind": "signLanguage",
              "quality": "hd",
              "height": 720,
              "url": "https://example.org/a.mp4",
              "format": "ytdlp"
            },
            {
              "language": "deu",
              "kind": "originalVersion",
              "quality": "fhd",
              "height": 720,
              "url": "https://example.org/a.mp4",
              "format": "mp4"
            },
            {
              "language": "deu",
              "kind": "clearSpeech",
              "quality": "uhd",
              "height": 720,
              "url": "https://example.org/a.mp4",
              "format": "mp4"
            }
          ],
          "subtitles": [
            {
              "language": "deu",
              "url": "https://example.org/a.vtt"
            }
          ],
          "isTrailer": false,
          "meta": {
            "imageUrl": "https://example.org/a.jpg",
            "genre": "Serie",
            "ageRating": 12,
            "seriesDescription": "a"
          },
          "restriction": {
            "kind": "age",
            "age": 16,
            "blocked": false
          }
        },
        "variant": {
          "language": "deu",
          "kind": "normal",
          "quality": "low",
          "height": 720,
          "url": "https://example.org/a.mp4",
          "format": "mp4"
        },
        "target": "/V/a.mp4",
        "subtitle": {
          "language": "deu",
          "url": "https://example.org/a.vtt"
        },
        "maxHeight": 720,
        "convert": {
          "method": "av1",
          "container": "mkv"
        },
        "wantSubtitle": true,
        "newDirs": [
          "/V/Serie"
        ]
      },
      "state": "converting",
      "progress": {
        "downloaded": 0,
        "total": null,
        "fraction": null,
        "bytesPerSec": 0.0
      },
      "attempts": 0,
      "originalSize": 1,
      "retryAt": 1,
      "lastError": {
        "kind": "ffmpegMissing"
      },
      "faults": 0,
      "notBefore": 1,
      "started": false
    },
    {
      "id": 5,
      "spec": {
        "item": {
          "id": "voll",
          "provider": "arte",
          "sender": "ARTE",
          "topic": "Serie",
          "title": "Titel (S01/E02)",
          "episodeTitle": "Titel",
          "isSeries": true,
          "episode": {
            "season": 1,
            "episode": 2,
            "episodeEnd": 3,
            "seasonSource": "api",
            "episodeSource": "parsed"
          },
          "description": "",
          "pageUrl": "",
          "broadcast": "2026-12-01T20:15:00",
          "durationSecs": 2700,
          "availableUntil": "2026-12-01T20:15:00",
          "variants": [
            {
              "language": "deu",
              "kind": "normal",
              "quality": "low",
              "height": 720,
              "url": "https://example.org/a.mp4",
              "format": "mp4"
            },
            {
              "language": "deu",
              "kind": "audioDescription",
              "quality": "normal",
              "height": 720,
              "url": "https://example.org/a.mp4",
              "format": "hls"
            },
            {
              "language": "deu",
              "kind": "signLanguage",
              "quality": "hd",
              "height": 720,
              "url": "https://example.org/a.mp4",
              "format": "ytdlp"
            },
            {
              "language": "deu",
              "kind": "originalVersion",
              "quality": "fhd",
              "height": 720,
              "url": "https://example.org/a.mp4",
              "format": "mp4"
            },
            {
              "language": "deu",
              "kind": "clearSpeech",
              "quality": "uhd",
              "height": 720,
              "url": "https://example.org/a.mp4",
              "format": "mp4"
            }
          ],
          "subtitles": [
            {
              "language": "deu",
              "url": "https://example.org/a.vtt"
            }
          ],
          "isTrailer": false,
          "meta": {
            "imageUrl": "https://example.org/a.jpg",
            "genre": "Serie",
            "ageRating": 12,
            "seriesDescription": "a"
          },
          "restriction": {
            "kind": "age",
            "age": 16,
            "blocked": false
          }
        },
        "variant": {
          "language": "deu",
          "kind": "normal",
          "quality": "low",
          "height": 720,
          "url": "https://example.org/a.mp4",
          "format": "mp4"
        },
        "target": "/V/a.mp4",
        "subtitle": {
          "language": "deu",
          "url": "https://example.org/a.vtt"
        },
        "maxHeight": 720,
        "convert": {
          "method": "av1",
          "container": "mkv"
        },
        "wantSubtitle": true,
        "newDirs": [
          "/V/Serie"
        ]
      },
      "state": "paused",
      "progress": {
        "downloaded": 0,
        "total": null,
        "fraction": null,
        "bytesPerSec": 0.0
      },
      "attempts": 0,
      "originalSize": 1,
      "retryAt": 1,
      "lastError": {
        "kind": "ffmpegMissing"
      },
      "faults": 0,
      "notBefore": 1,
      "started": false
    },
    {
      "id": 6,
      "spec": {
        "item": {
          "id": "voll",
          "provider": "arte",
          "sender": "ARTE",
          "topic": "Serie",
          "title": "Titel (S01/E02)",
          "episodeTitle": "Titel",
          "isSeries": true,
          "episode": {
            "season": 1,
            "episode": 2,
            "episodeEnd": 3,
            "seasonSource": "api",
            "episodeSource": "parsed"
          },
          "description": "",
          "pageUrl": "",
          "broadcast": "2026-12-01T20:15:00",
          "durationSecs": 2700,
          "availableUntil": "2026-12-01T20:15:00",
          "variants": [
            {
              "language": "deu",
              "kind": "normal",
              "quality": "low",
              "height": 720,
              "url": "https://example.org/a.mp4",
              "format": "mp4"
            },
            {
              "language": "deu",
              "kind": "audioDescription",
              "quality": "normal",
              "height": 720,
              "url": "https://example.org/a.mp4",
              "format": "hls"
            },
            {
              "language": "deu",
              "kind": "signLanguage",
              "quality": "hd",
              "height": 720,
              "url": "https://example.org/a.mp4",
              "format": "ytdlp"
            },
            {
              "language": "deu",
              "kind": "originalVersion",
              "quality": "fhd",
              "height": 720,
              "url": "https://example.org/a.mp4",
              "format": "mp4"
            },
            {
              "language": "deu",
              "kind": "clearSpeech",
              "quality": "uhd",
              "height": 720,
              "url": "https://example.org/a.mp4",
              "format": "mp4"
            }
          ],
          "subtitles": [
            {
              "language": "deu",
              "url": "https://example.org/a.vtt"
            }
          ],
          "isTrailer": false,
          "meta": {
            "imageUrl": "https://example.org/a.jpg",
            "genre": "Serie",
            "ageRating": 12,
            "seriesDescription": "a"
          },
          "restriction": {
            "kind": "age",
            "age": 16,
            "blocked": false
          }
        },
        "variant": {
          "language": "deu",
          "kind": "normal",
          "quality": "low",
          "height": 720,
          "url": "https://example.org/a.mp4",
          "format": "mp4"
        },
        "target": "/V/a.mp4",
        "subtitle": {
          "language": "deu",
          "url": "https://example.org/a.vtt"
        },
        "maxHeight": 720,
        "convert": {
          "method": "av1",
          "container": "mkv"
        },
        "wantSubtitle": true,
        "newDirs": [
          "/V/Serie"
        ]
      },
      "state": "completed",
      "progress": {
        "downloaded": 0,
        "total": null,
        "fraction": null,
        "bytesPerSec": 0.0
      },
      "attempts": 0,
      "originalSize": 1,
      "retryAt": 1,
      "lastError": {
        "kind": "ffmpegMissing"
      },
      "faults": 0,
      "notBefore": 1,
      "started": false
    },
    {
      "id": 7,
      "spec": {
        "item": {
          "id": "voll",
          "provider": "arte",
          "sender": "ARTE",
          "topic": "Serie",
          "title": "Titel (S01/E02)",
          "episodeTitle": "Titel",
          "isSeries": true,
          "episode": {
            "season": 1,
            "episode": 2,
            "episodeEnd": 3,
            "seasonSource": "api",
            "episodeSource": "parsed"
          },
          "description": "",
          "pageUrl": "",
          "broadcast": "2026-12-01T20:15:00",
          "durationSecs": 2700,
          "availableUntil": "2026-12-01T20:15:00",
          "variants": [
            {
              "language": "deu",
              "kind": "normal",
              "quality": "low",
              "height": 720,
              "url": "https://example.org/a.mp4",
              "format": "mp4"
            },
            {
              "language": "deu",
              "kind": "audioDescription",
              "quality": "normal",
              "height": 720,
              "url": "https://example.org/a.mp4",
              "format": "hls"
            },
            {
              "language": "deu",
              "kind": "signLanguage",
              "quality": "hd",
              "height": 720,
              "url": "https://example.org/a.mp4",
              "format": "ytdlp"
            },
            {
              "language": "deu",
              "kind": "originalVersion",
              "quality": "fhd",
              "height": 720,
              "url": "https://example.org/a.mp4",
              "format": "mp4"
            },
            {
              "language": "deu",
              "kind": "clearSpeech",
              "quality": "uhd",
              "height": 720,
              "url": "https://example.org/a.mp4",
              "format": "mp4"
            }
          ],
          "subtitles": [
            {
              "language": "deu",
              "url": "https://example.org/a.vtt"
            }
          ],
          "isTrailer": false,
          "meta": {
            "imageUrl": "https://example.org/a.jpg",
            "genre": "Serie",
            "ageRating": 12,
            "seriesDescription": "a"
          },
          "restriction": {
            "kind": "age",
            "age": 16,
            "blocked": false
          }
        },
        "variant": {
          "language": "deu",
          "kind": "normal",
          "quality": "low",
          "height": 720,
          "url": "https://example.org/a.mp4",
          "format": "mp4"
        },
        "target": "/V/a.mp4",
        "subtitle": {
          "language": "deu",
          "url": "https://example.org/a.vtt"
        },
        "maxHeight": 720,
        "convert": {
          "method": "av1",
          "container": "mkv"
        },
        "wantSubtitle": true,
        "newDirs": [
          "/V/Serie"
        ]
      },
      "state": "failed",
      "error": {
        "kind": "http",
        "detail": 404
      },
      "progress": {
        "downloaded": 0,
        "total": null,
        "fraction": null,
        "bytesPerSec": 0.0
      },
      "attempts": 0,
      "originalSize": 1,
      "retryAt": 1,
      "lastError": {
        "kind": "ffmpegMissing"
      },
      "faults": 0,
      "notBefore": 1,
      "started": false
    },
    {
      "id": 8,
      "spec": {
        "item": {
          "id": "voll",
          "provider": "arte",
          "sender": "ARTE",
          "topic": "Serie",
          "title": "Titel (S01/E02)",
          "episodeTitle": "Titel",
          "isSeries": true,
          "episode": {
            "season": 1,
            "episode": 2,
            "episodeEnd": 3,
            "seasonSource": "api",
            "episodeSource": "parsed"
          },
          "description": "",
          "pageUrl": "",
          "broadcast": "2026-12-01T20:15:00",
          "durationSecs": 2700,
          "availableUntil": "2026-12-01T20:15:00",
          "variants": [
            {
              "language": "deu",
              "kind": "normal",
              "quality": "low",
              "height": 720,
              "url": "https://example.org/a.mp4",
              "format": "mp4"
            },
            {
              "language": "deu",
              "kind": "audioDescription",
              "quality": "normal",
              "height": 720,
              "url": "https://example.org/a.mp4",
              "format": "hls"
            },
            {
              "language": "deu",
              "kind": "signLanguage",
              "quality": "hd",
              "height": 720,
              "url": "https://example.org/a.mp4",
              "format": "ytdlp"
            },
            {
              "language": "deu",
              "kind": "originalVersion",
              "quality": "fhd",
              "height": 720,
              "url": "https://example.org/a.mp4",
              "format": "mp4"
            },
            {
              "language": "deu",
              "kind": "clearSpeech",
              "quality": "uhd",
              "height": 720,
              "url": "https://example.org/a.mp4",
              "format": "mp4"
            }
          ],
          "subtitles": [
            {
              "language": "deu",
              "url": "https://example.org/a.vtt"
            }
          ],
          "isTrailer": false,
          "meta": {
            "imageUrl": "https://example.org/a.jpg",
            "genre": "Serie",
            "ageRating": 12,
            "seriesDescription": "a"
          },
          "restriction": {
            "kind": "age",
            "age": 16,
            "blocked": false
          }
        },
        "variant": {
          "language": "deu",
          "kind": "normal",
          "quality": "low",
          "height": 720,
          "url": "https://example.org/a.mp4",
          "format": "mp4"
        },
        "target": "/V/a.mp4",
        "subtitle": {
          "language": "deu",
          "url": "https://example.org/a.vtt"
        },
        "maxHeight": 720,
        "convert": {
          "method": "av1",
          "container": "mkv"
        },
        "wantSubtitle": true,
        "newDirs": [
          "/V/Serie"
        ]
      },
      "state": "cancelled",
      "progress": {
        "downloaded": 0,
        "total": null,
        "fraction": null,
        "bytesPerSec": 0.0
      },
      "attempts": 0,
      "originalSize": 1,
      "retryAt": 1,
      "lastError": {
        "kind": "ffmpegMissing"
      },
      "faults": 0,
      "notBefore": 1,
      "started": false
    }
  ],
  "running": true,
  "maxParallel": 3,
  "ffmpegFound": true,
  "closedUntil": 1
}

export const events: QueueEvent[] = [
  {
    "type": "changed",
    "job": {
      "id": 1,
      "spec": {
        "item": {
          "id": "voll",
          "provider": "arte",
          "sender": "ARTE",
          "topic": "Serie",
          "title": "Titel (S01/E02)",
          "episodeTitle": "Titel",
          "isSeries": true,
          "episode": {
            "season": 1,
            "episode": 2,
            "episodeEnd": 3,
            "seasonSource": "api",
            "episodeSource": "parsed"
          },
          "description": "",
          "pageUrl": "",
          "broadcast": "2026-12-01T20:15:00",
          "durationSecs": 2700,
          "availableUntil": "2026-12-01T20:15:00",
          "variants": [
            {
              "language": "deu",
              "kind": "normal",
              "quality": "low",
              "height": 720,
              "url": "https://example.org/a.mp4",
              "format": "mp4"
            },
            {
              "language": "deu",
              "kind": "audioDescription",
              "quality": "normal",
              "height": 720,
              "url": "https://example.org/a.mp4",
              "format": "hls"
            },
            {
              "language": "deu",
              "kind": "signLanguage",
              "quality": "hd",
              "height": 720,
              "url": "https://example.org/a.mp4",
              "format": "ytdlp"
            },
            {
              "language": "deu",
              "kind": "originalVersion",
              "quality": "fhd",
              "height": 720,
              "url": "https://example.org/a.mp4",
              "format": "mp4"
            },
            {
              "language": "deu",
              "kind": "clearSpeech",
              "quality": "uhd",
              "height": 720,
              "url": "https://example.org/a.mp4",
              "format": "mp4"
            }
          ],
          "subtitles": [
            {
              "language": "deu",
              "url": "https://example.org/a.vtt"
            }
          ],
          "isTrailer": false,
          "meta": {
            "imageUrl": "https://example.org/a.jpg",
            "genre": "Serie",
            "ageRating": 12,
            "seriesDescription": "a"
          },
          "restriction": {
            "kind": "age",
            "age": 16,
            "blocked": false
          }
        },
        "variant": {
          "language": "deu",
          "kind": "normal",
          "quality": "low",
          "height": 720,
          "url": "https://example.org/a.mp4",
          "format": "mp4"
        },
        "target": "/V/a.mp4",
        "subtitle": {
          "language": "deu",
          "url": "https://example.org/a.vtt"
        },
        "maxHeight": 720,
        "convert": {
          "method": "av1",
          "container": "mkv"
        },
        "wantSubtitle": true,
        "newDirs": [
          "/V/Serie"
        ]
      },
      "state": "queued",
      "progress": {
        "downloaded": 0,
        "total": null,
        "fraction": null,
        "bytesPerSec": 0.0
      },
      "attempts": 0,
      "originalSize": 1,
      "retryAt": 1,
      "lastError": {
        "kind": "ffmpegMissing"
      },
      "faults": 0,
      "notBefore": 1,
      "started": false
    }
  },
  {
    "type": "removed",
    "ids": [
      1
    ]
  },
  {
    "type": "reload"
  },
  {
    "type": "running",
    "running": true
  },
  {
    "type": "parallelism",
    "max": 3
  },
  {
    "type": "window",
    "closedUntil": 1
  }
]

export const progress: ProgressEvent = [
  {
    "id": 1,
    "progress": {
      "downloaded": 1,
      "total": 2,
      "fraction": 0.5,
      "bytesPerSec": 1.5
    }
  }
]

export const encoders: MethodInfo[] = [
  {
    "id": "av1",
    "device": "a",
    "available": true,
    "reason": null
  },
  {
    "id": "av1Gpu",
    "device": "a",
    "available": true,
    "reason": null
  },
  {
    "id": "av1Small",
    "device": "a",
    "available": true,
    "reason": null
  },
  {
    "id": "h265",
    "device": "a",
    "available": true,
    "reason": null
  },
  {
    "id": "h265Small",
    "device": "a",
    "available": true,
    "reason": null
  }
]
