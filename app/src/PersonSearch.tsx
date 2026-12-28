// A search for a person, whether he plays or works at a club: until something is typed, the best players and the best
// staff, you among them, then the best matches (see `RowSearch`).

import { call } from "./api";
import { searchOrder } from "./appearance";
import { jobLabel, paletteText, positionLabel, profileText, staffListText } from "./labels";
import { PersonFace, PICTURE_SIZE, WithPicture } from "./Picture";
import { type Matches, RESULT_LIMIT, RowSearch } from "./RowSearch";
import type { PlayerPage, StaffPage } from "./types";

/** How many of the rows are for players at most, while there are staff to fill the rest. */
const PLAYERS_FIRST = 5;

export interface FoundPerson {
  kind: "player" | "staff";
  uid: number;
  name: string;
  /** What he does and where: his club, or that he has none, and his positions or his job. */
  about: string;
  /** His club's UID, for the shirt that stands in for a player's face. */
  club: number | null;
}

/** The people that match `query`: players first, then staff; one who plays and works is a player. */
async function ask(query: string): Promise<Matches<FoundPerson>> {
  const [players, staff] = await Promise.all([
    call<PlayerPage>("search_players", { query, limit: RESULT_LIMIT, ...searchOrder() }),
    call<StaffPage>("search_staff", { query, limit: RESULT_LIMIT, ...searchOrder() }),
  ]);
  const playing = new Set(players.rows.map((player) => player.uid));
  const others = staff.rows.filter((member) => !playing.has(member.uid));
  const shown = players.rows.slice(0, Math.max(PLAYERS_FIRST, RESULT_LIMIT - others.length));
  const rows: FoundPerson[] = [
    ...shown.map((player) => ({
      kind: "player" as const,
      uid: player.uid,
      name: player.name,
      about: [player.club ?? profileText.freeAgent, player.positions.map(positionLabel).join(", ")]
        .filter(Boolean)
        .join(" · "),
      club: player.clubUid,
    })),
    ...others.slice(0, RESULT_LIMIT - shown.length).map((member) => ({
      kind: "staff" as const,
      uid: member.uid,
      name: member.name,
      about: [member.club ?? profileText.unemployed, member.job !== null && jobLabel(member.job)]
        .filter(Boolean)
        .join(" · "),
      club: null,
    })),
  ];
  return { rows, total: players.total + staff.total - (staff.rows.length - others.length) };
}

const WORDS = {
  results: staffListText.nav,
  searching: paletteText.searching,
  failed: paletteText.failed,
  empty: paletteText.empty,
};

interface PersonSearchProps {
  /** The box's name for assistive technology, and what it says while empty. */
  label: string;
  onPick: (person: FoundPerson) => void;
  /** Escape in the box. */
  onCancel: () => void;
}

export function PersonSearch({ label, onPick, onCancel }: PersonSearchProps) {
  return (
    <RowSearch
      label={label}
      placeholder={label}
      ask={ask}
      keyOf={(person) => person.uid}
      words={{ ...WORDS, results: label }}
      onPick={onPick}
      onCancel={onCancel}
    >
      {(person) => (
        <>
          <WithPicture
            picture={
              <PersonFace
                uid={person.uid}
                name={person.name}
                size={PICTURE_SIZE.rowFace}
                shirt={person.kind === "player"}
                club={person.club}
              />
            }
          >
            {person.name}
          </WithPicture>
          <span className="muted person-about">{person.about}</span>
        </>
      )}
    </RowSearch>
  );
}
