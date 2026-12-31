// Whom a set of changes is for, picked in a line: a select for the kind of place, and a box that searches the nations
// or the leagues where it is one of them, or the clubs, picked one by one. The scenarios and a template for many ask
// for it (see `PackageView`), and an automation does (see `AutomationsDialog`).

import { useEffect, useMemo, useState } from "react";
import { ClubSearch } from "./ClubSearch";
import { packagePlaces } from "./editing";
import { packageText as text, shapingText } from "./labels";
import { Picker, type Suggestion } from "./Suggest";
import type { NamedThing, PackagePlaces, Whom } from "./types";

/** The kinds of places there are, by what the select calls them. */
export type PlaceKind = keyof typeof text.places;

/** A place that is picked, or a nation or a league still to be picked (`uid` null). */
export interface Place {
  kind: PlaceKind;
  uid: number | null;
  /** The clubs picked one by one. */
  clubs?: readonly NamedThing[];
}

/** The nations and leagues there are, read once the dialog is up; null until then. */
export function usePlaces(onError: (error: unknown) => void): PackagePlaces | null {
  const [places, setPlaces] = useState<PackagePlaces | null>(null);
  useEffect(() => {
    let current = true;
    packagePlaces().then(
      (read) => current && setPlaces(read),
      (e) => current && onError(e),
    );
    return () => {
      current = false;
    };
    // Read once: what an error does may be another function each time.
  }, []);
  return places;
}

/** A place of `kind` to start from: the user's own nation or league, where it is one. */
export const placeOf = (kind: PlaceKind, places: PackagePlaces | null): Place => ({
  kind,
  uid: (kind === "nation" ? places?.nation : kind === "league" ? places?.league : null) ?? null,
});

/** The nation or the league that is picked, by name. */
export function pickedThing(place: Place, places: PackagePlaces): NamedThing | null {
  const list = place.kind === "nation" ? places.nations : place.kind === "league" ? places.leagues : [];
  const found = list.find((one) => one.uid === place.uid);
  return found ? { uid: found.uid, name: found.name } : null;
}

/** Whom `place` stands for in a package; null while a nation, a league or the first club is still to be picked. */
export function whomOf(place: Place, places: PackagePlaces | null): Whom | null {
  switch (place.kind) {
    case "everyone":
      return {};
    case "myClubs":
      return { myClubs: true };
    case "topDivisions":
      return { division: "top" };
    case "clubs":
      return place.clubs?.length ? { clubs: [...place.clubs] } : null;
    default: {
      const picked = places && pickedThing(place, places);
      return picked && (place.kind === "nation" ? { nations: [picked] } : { leagues: [picked] });
    }
  }
}

/** The place that stands for `whom`, as `whomOf` made it. */
export function placeOfWhom({ myClubs, division, nations, leagues, clubs }: Whom): Place {
  if (clubs?.length) {
    return { kind: "clubs", uid: null, clubs };
  }
  const [nation, league] = [nations?.[0], leagues?.[0]];
  if (nation || league) {
    return { kind: nation ? "nation" : "league", uid: (nation ?? league)?.uid ?? null };
  }
  return { kind: myClubs ? "myClubs" : division === "top" ? "topDivisions" : "everyone", uid: null };
}

/** A league or a competition for a `Picker`: under its nation, whose name finds it too. */
export function inNation(uid: number, label: string, nation: string | null): Suggestion {
  return { value: String(uid), label, group: nation ?? undefined, words: nation ?? undefined };
}

interface WhomPickerProps {
  /** The kinds to choose from; with one alone there is no select. */
  kinds: readonly PlaceKind[];
  /** Null until they are read: no nation and no league can be picked before. */
  places: PackagePlaces | null;
  value: Place;
  onChange: (place: Place) => void;
  /** Whether what it is for is said beside it: the select has its name for assistive technology alone. */
  bare?: boolean;
}

export function WhomPicker({ kinds, places, value, onChange, bare = false }: WhomPickerProps) {
  const nations = useMemo(
    () => places?.nations.map(({ uid, name }): Suggestion => ({ value: String(uid), label: name })) ?? [],
    [places],
  );
  // The leagues stand under their nations, and are found by them too: many have the same name.
  const leagues = useMemo(
    () => places?.leagues.map(({ uid, name, nation }) => inNation(uid, name, nation)) ?? [],
    [places],
  );
  const named = value.kind === "nation" || value.kind === "league" ? value.kind : null;
  const label = named === "league" ? text.league : text.nation;
  const picker = named !== null && (
    <Picker
      key={named}
      label={label}
      placeholder={text.pick}
      value={value.uid === null ? "" : String(value.uid)}
      options={named === "nation" ? nations : leagues}
      onChange={(uid) => onChange({ kind: named, uid: Number(uid) })}
    />
  );
  return kinds.length > 1 ? (
    <span className="package-choice">
      <label>
        <span className={bare ? "sr-only" : undefined}>{text.for}</span>
        <select
          name="place"
          value={value.kind}
          onChange={(e) => onChange(placeOf(e.currentTarget.value as PlaceKind, places))}
        >
          {kinds.map((kind) => (
            <option key={kind} value={kind}>
              {text.places[kind]}
            </option>
          ))}
        </select>
      </label>
      {picker}
      {value.kind === "clubs" && (
        <ClubList clubs={value.clubs ?? []} onChange={(clubs) => onChange({ ...value, clubs })} />
      )}
    </span>
  ) : (
    <span className="package-choice">
      <span>{label}</span>
      {picker}
    </span>
  );
}

/** The clubs picked one by one, and the search that adds one: open from the start while there is none. */
function ClubList({ clubs, onChange }: { clubs: readonly NamedThing[]; onChange: (clubs: NamedThing[]) => void }) {
  const [adding, setAdding] = useState(clubs.length === 0);
  return (
    <span className="whom-clubs">
      {clubs.length > 0 && (
        <ul className="compare-chips">
          {clubs.map(({ uid, name = `#${uid}` }) => (
            <li key={uid} className="compare-chip">
              <span className="compare-chip-name">{name}</span>
              <button
                type="button"
                className="icon-button"
                aria-label={shapingText.remove(name)}
                onClick={() => onChange(clubs.filter((club) => club.uid !== uid))}
              >
                <svg viewBox="0 0 20 20" aria-hidden="true">
                  <path d="m5 5 10 10M15 5 5 15" />
                </svg>
              </button>
            </li>
          ))}
        </ul>
      )}
      {adding ? (
        <ClubSearch
          label={text.addClub}
          onPick={({ uid, name }) => {
            setAdding(false);
            if (!clubs.some((club) => club.uid === uid)) {
              onChange([...clubs, { uid, name }]);
            }
          }}
          onCancel={() => setAdding(false)}
        />
      ) : (
        <button type="button" className="whom-add" onClick={() => setAdding(true)}>
          {text.addClub}
        </button>
      )}
    </span>
  );
}
