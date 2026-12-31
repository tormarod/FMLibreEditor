# FM27: what the user's scouts know of a player

Where the game keeps the reports the user's staff wrote of players: how well they know each, the stars they give his
abilities and how much they recommend him. Found on the Windows Game Pass build 0.9.2701.0, on a save of 22 October 2033
with 508 reports, by comparing them with the game's own pages, and read the same on the Steam build 27314995, on a save
of 24 October 2026 with 871 of them. The editor only reads them (`scout_reports.rs`): the scouts' columns and filters of
the player list, the Scouts line of a player's profile, and which players the realistic career mode shows as they are.

## Finding them

A human manager's own object, the one that says whether the manager can be sacked (`unsackable`), has a list at
`+0x110`: three pointers (begin, end and the end of the room) around pointers to the reports, one for each player
scouted. There were as many as the game's Recruitment page said, all of them on players of the save.

- Nobody of the user's own club is in the list. 22 of the 508 had no club.
- A second list of the same kind, at `+0x128`, had 90 reports of another team. It is not read.

On the Mac the manager's own block starts 8 bytes earlier, but the list is at `+0x110` there too. I read it on Steam
build 27314995 (Apple silicon), on a save of 19 July 2027: 1,670 reports, all of them on players of the save, and laid
out alike.

The list is taken only where its entries are reports on players of the save. Where they are not, the editor shows
nothing of the scouts, and does not offer to go by them.

## A report

0x48 bytes:

| Offset | Type | What it holds |
| --- | --- | --- |
| `+0x00` | pointer | the player's identity block |
| `+0x08` | pointer | the scout |
| `+0x10` | pointer | the team it was written for |
| `+0x18` | date | the day of the report: `u16` day of the year (low 9 bits), `u16` year |
| `+0x30` | pointer | a record with the rest, 0x1B0 bytes |
| `+0x38` | mask | the positions the report is about |
| `+0x3C` | `u8` | the scout's own recommendation, 0 to 100 |
| `+0x3D`, `+0x3E` | `u8` | the stars of his current ability: the least and the most |
| `+0x3F` | `u8` | how well he is known, in percent |
| `+0x40` | `u8` | the game's step for that |

The record at `+0x30` has the stars of his potential at `+0x82` and `+0x83`, again the least and the most. What else it
holds was not worked out.

## The stars

A number from 11 to 20 is a half to five gold stars. 1 to 10 should be as many silver ones: no report of the save had
one. The least and the most differ while the scouts are not sure, by up to 2 stars for the current ability and up to 3
for the potential; the game draws the stars between them empty.

## The recommendation

The game shows it as a letter, on the Scout side of its report. These are the borders seen, by sorting the game's Player
Database by it:

| Letter | From | Letter | From | Letter | From |
| --- | --- | --- | --- | --- | --- |
| A+ | 90 | B+ | 72 | C+ | 60 |
| A | 82 | B | 68 | C | 56 |
| A- | 76 | B- | 64 | C- | 52 |

Below that come D (seen from 31 to 51), E (22 to 28) and F (13 to 16), and at 4 there is a dash and no letter. Where
exactly those meet was not seen, as no report of the saves read has a number in between: the editor takes 30, 20 and 10.

### The overall recommendation

The letter at the top of a player's page and in the game's lists is another one, the "Overall Recommendation". Where an
analyst has a grade for the player too, it is the mean of the two: 84 (an A) with the analyst's B- made a B+, and 16 (an
F) with an A made a D. Of 14 players of the game's list it was the scout's own letter for 11. The analyst's grade is in
neither record: the game works it out from the player's statistics when it shows it. So the editor shows the scout's, by
the game's name for it, and says in its hover text that the overall one also counts the analyst's.

## How well a player is known

| Step | The game's word | Percent seen |
| --- | --- | --- |
| 2 | Minimal | 32 to 40 |
| 3 | Marginal | 42 to 60 |
| 4 | Reasonable | 61 to 70 |
| 5 | Extensive | 90 to 100 |

From step 4 the game shows most of a player's attributes as numbers and names his traits; below it shows ranges and asks
for more scouting. That is where the editor draws the line too: 388 of the 508 were known that well.

## Checked against

Four players' own pages, one of each step: 40, 60, 66 and 100 percent, with their stars, ranges, letters and dates; and
the list of the game's Player Database with "Scouted players only", sorted by recommendation.
