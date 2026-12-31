# FM27: what a player did this season

Where the game keeps the counts of a player's matches this season: minutes, goals and assists, and the finer ones, such
as passes, tackles won and expected goals. Found on the Windows Game Pass build 0.9.2701.0, on a save of 14 October 2033
with 70,628 players, by comparing the memory of a few players with the game's own Season Stats page, and read the same on
the Steam build 27314995, on a save of 24 October 2026. The editor only reads them (`season_stats.rs`): the Statistics
tab of a player's profile, the figures of the player list, and "Value for money" in the Scouting tab.

## Finding them

A player points at his season's record at `+0x108`, right after the record of his familiarity with the tactics. The
record holds pointers to a block for each kind of match he played, null where he played none, and the id of his person:

| Offset | Type | What it holds |
| --- | --- | --- |
| `+0x20` | pointer | the block of his friendlies |
| `+0x28` | pointer | the block of his league matches |
| `+0x30` | pointer | the block of the cups of his nation |
| `+0x38` | pointer | the block of the continental competitions |
| `+0x40`, `+0x58` | pointer | blocks of his national teams, not read |
| `+0x48` | pointer | league, cups and continental together, as the game's page adds them up |
| `+0x60` | `u32` | the person's id, as at `+0x290` of the player |

The league is the one the player's **team** plays in (`[team] competition`), not his club's: a B team's players and a
women's team's are in leagues of their own. The record holds what he did for the team he is in now: a player who moved
starts again from nothing, as on the game's page.

On the Mac the player's fields before his person block stand 8 bytes earlier, and so does this one: the record is at
`+0x100`, and is laid out alike. I read it on Steam build 27314995 (Apple silicon), on a save of 19 July 2027. All
40,312 players point at a record that names them. 19,514 have a block at `+0x48`, and in each of them the minutes,
starts, goals, assists and yellow cards of the league, the cups and the continental matches add up to it.

The editor looks at 400 players first, and shows the figures only where at least 95 of 100 of the records it finds name
their player.

## A block

| Offset | Type | What it holds |
| --- | --- | --- |
| `+0x00` | pointer | the finer counts (below) |
| `+0x08` | `u16` | his match ratings added up, in tenths |
| `+0x0A` | `u16` | minutes |
| `+0x0C` | `u8` | matches started |
| `+0x0D` | `u8` | matches he came on in |
| `+0x0E` | `u8` | matches he got a rating in: the average rating is `+0x08` / 10 / this |
| `+0x0F` | `u8` | goals |
| `+0x10` | `u8` | assists |
| `+0x11` | `u8` | goals conceded, for a goalkeeper |
| `+0x12`, `+0x13` | `u8` | penalties taken, penalties scored |
| `+0x14` | `u8` | times player of the match |
| `+0x15`, `+0x16` | `u8` | red cards, yellow cards |
| `+0x17` | `u8` | clean sheets |

## The finer counts

Each is a `u16`; the expected goals and assists are in hundredths. The game's page has a row for each competition, which
it adds up apart, so those two can be a hundredth off there: 1.29 expected assists in the league for the 1.28 of its
block, with the same 1.88 in all.

| Offset | What it counts | Offset | What it counts |
| --- | --- | --- | --- |
| `+0x08` | passes tried | `+0x3C` | interceptions |
| `+0x0A` | passes completed | `+0x3E` | chances created |
| `+0x0C` | tackles tried | `+0x44` | possession lost |
| `+0x0E` | tackles won | `+0x46` | possession won |
| `+0x10` | headers tried | `+0x48` | expected goals |
| `+0x12` | headers won | `+0x4A` | expected assists |
| `+0x14` | dribbles | `+0x4C` | clearances |
| `+0x16` | fouls | `+0x64` | progressive passes |
| `+0x1A` | shots | `+0x70` | crosses tried |
| `+0x1C` | shots on target | `+0x72` | crosses completed |
| `+0x36` | key passes | `+0x74` | shots blocked |

A goalkeeper has his saves where the others have their headers: the ones he held at `+0x10`, the ones he parried at
`+0x12` and the ones he tipped at `+0x32`; the expected goals of the shots on target he faced are at `+0x34`. For the
others those two places count crosses in open play. What the rest of the block counts was not worked out.

## Which leagues are counted in full

The game plays some leagues' matches in full and counts everything there. Of the others it plays only some matches that
way, or none. Goals, assists, shots, passes, tackles, fouls and the expected goals and assists are there for all of them.
The rest counts only the matches played in full, and says too little of a season: key passes, chances created, dribbles,
crosses, progressive passes, possession won and lost, interceptions, headers, clearances, blocks and saves.

No flag for that was found, so the editor goes by the counts. A player loses the ball at least as often as a pass of his
goes wrong. In the leagues counted in full, 95 to 100 of 100 players who played enough lost it at all, and they lost it
1.10 to 1.39 times for each such pass; in the others from 1.04 down to 0. Only leagues past 95 of 100 and 1.05 times
get the finer figures.

## What the editor makes of it

The game has no such measure; this is the editor's own estimate. A player is placed among those of his part of the pitch
in his league who played at least a quarter of the most minutes anyone there did, once there are ten of them. How well he
plays is his average rating for 40 of 100, and for the rest the eight figures (a goalkeeper's five) his part of the pitch
is judged by, each as his place among the others. A figure the game does not count in his league leaves its share to the
rating. "Value for money" sets that place beside his place by value, or by wage.

## Not found

- The matches one by one, or a season split by month: the blocks are sums.
- The seasons before this one, in this detail.
- A shot's or a pass's place on the pitch.
