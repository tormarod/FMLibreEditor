// Players and clubs to test with, picked from the save on each run. Fixed ones go stale as a save moves on: a player
// heals, serves his ban, changes clubs, or the human manager takes over another club.

/** The clubs of the human managers, whose players the tests leave alone. */
export async function humanClubs(app) {
  const staff = (await app.must("search_staff", { query: "", limit: 20 })).rows;
  return staff.filter((member) => member.isHuman && member.clubUid != null).map((member) => member.clubUid);
}

/** The men's clubs no human manages, best known first, as the Clubs tab lists them. */
export async function topClubs(app, count = 20) {
  const human = await humanClubs(app);
  const clubs = (await app.must("search_clubs", { query: "", limit: count + human.length, filter: { women: false } })).rows;
  return clubs.filter((club) => !human.includes(club.uid)).slice(0, count);
}

/** As `topClubs`, those the game keeps money for: a club of a nation whose leagues are not played has no budget to change. */
export async function clubsWithMoney(app, count) {
  const clubs = [];
  for (const club of await topClubs(app, 60)) {
    if (clubs.length === count) break;
    if ((await app.must("club_details", { uid: club.uid })).finances !== null) clubs.push(club);
  }
  return clubs;
}

/** The players of `club`, best first. */
export async function clubPlayers(app, club, limit = 40) {
  return (await app.must("search_players", { query: "", limit, filter: { clubUid: club.uid } })).rows;
}

/**
 * The first player whose details `wanted` accepts, among the best players of the best known clubs, with his club; null
 * when there is none.
 */
export async function findPlayer(app, wanted, { clubs = 30, perClub = 30 } = {}) {
  for (const club of await topClubs(app, clubs)) {
    for (const player of await clubPlayers(app, club, perClub)) {
      const details = await app.must("player_details", { uid: player.uid });
      if (wanted(details, club)) return { player: details, club };
    }
  }
  return null;
}

/** The game's pool of contracts as the probe reads it: how many slots are free and used. */
export function contractPool(probe) {
  const line = probe.run(["pools"]).split(/\r?\n/).find((l) => l.includes("FULL_CONTRACT"));
  const match = line?.match(/(\d+) free\s+(\d+) used/);
  return match ? { free: Number(match[1]), used: Number(match[2]) } : null;
}

/**
 * Whether the pool, read as `was` and then as `now`, gave one slot in between, or is as it was: with no slot of its own
 * free, the app puts a contract into the game's heap.
 */
export function poolGaveOne(was, now) {
  if (!was || !now) return false;
  const given = was.free - now.free;
  return given === now.used - was.used && (given === 1 || given === 0);
}

/** The players the game plans to retire, from the probe's list: UIDs, soonest first. */
export function retiringPlayers(probe) {
  const uids = [];
  for (const line of probe.run(["retirements"]).split(/\r?\n/)) {
    const match = line.match(/\(UID (\d+),/);
    if (match) uids.push(Number(match[1]));
  }
  return uids;
}
