import { memo, useMemo, useState } from "react";
import { hiddenSort, useHidden } from "./appearance";
import {
  nextSortKeys,
  PLAYER_COLUMNS,
  PLAYER_DEFAULT_COLUMNS,
  PLAYER_LAYOUTS,
  readSortKeys,
  sortName,
  useTableLayout,
  type LayoutKind,
} from "./columns";
import { ComparisonTray } from "./Comparison";
import { ExportButton } from "./ExportDialog";
import { useKept } from "./kept";
import { playerListText } from "./labels";
import { ListBrowser, type ListRequest } from "./ListBrowser";
import { MassEditButton } from "./MassEditDialog";
import { MOST_MOVED, MoveSeveralDialog } from "./MoveSeveralDialog";
import { countFilters, PlayerFilterBar, toPlayerFilter, type PlayerFilterFields } from "./PlayerFilters";
import { PlayerProfile } from "./PlayerProfile";
import { restored, useSnapshot } from "./restore";
import { SavedFilterControls } from "./SavedFilterControls";
import { PLAYER_FILTERS, readFields, readOrder } from "./savedFilters";
import type { PlayerOrder, PlayerSummary } from "./types";
import type { Comparison } from "./useComparison";
import { wagePeriod } from "./wagePeriod";

const text = playerListText;

/** What the list is in until a column head is clicked: the best players first. */
const DEFAULT_ORDER: PlayerOrder = { by: "currentAbility", ascending: false };

/** The order instead of it while the current ability is hidden. */
const BY_NAME: PlayerOrder = { by: "name", ascending: true };

/** The columns whose first click sorts from A to Z or from the earliest date; the numbers start with the highest. */
const FIRST_ASCENDING: ReadonlySet<string> = new Set(["name", "nation", "club", "contractExpires", "fullName"]);

/** Where the layout of the list's columns is kept (see columns.tsx). */
const LAYOUT_KEY = "fmlibre.table.players";

/** Where the layouts the user saves under a name are kept, and the ready-made ones. */
const LAYOUTS: LayoutKind = { storageKey: "fmlibre.layouts.players", ready: PLAYER_LAYOUTS };

/** The sort keys from a stored value, e.g. after the language was switched. */
const readOrders = (value: unknown) => readSortKeys(value, readOrder);

/** The name of what the list is sorted by, as the line beside the search box says it. */
function sortedName(by: PlayerOrder["by"]): string {
  return Object.prototype.hasOwnProperty.call(text.sortNames, by)
    ? text.sortNames[by as keyof typeof text.sortNames]
    : sortName(PLAYER_COLUMNS, by);
}

interface PlayerBrowserProps {
  version: number;
  active: boolean;
  /** Whether the game's layout tells women from men, for the filter that keeps to one of them. */
  genderKnown: boolean;
  /** Whether the game's layout places its mark of the players it made, for the filter that keeps to them (newgens). */
  madeByGameKnown: boolean;
  /** Whether a human manager runs a club: only then are there players of the user's clubs to leave out. */
  ownsClubs: boolean;
  /** The players picked for a comparison, which the tray under the table shows (see `useComparison`). */
  comparison: Comparison;
  /** What the command palette asks of the list (see `ListRequest`). */
  request: ListRequest<PlayerSummary> | null;
}

/** The players table with the profile of the selected player beside it. */
function PlayerBrowserView({
  version,
  active,
  genderKnown,
  madeByGameKnown,
  ownsClubs,
  comparison,
  request,
}: PlayerBrowserProps) {
  // The filters and the sort start as they were before the language was switched, if it was (see `restore.ts`).
  const [fields, setFields] = useState<PlayerFilterFields>(() => restored("playerFields", readFields));
  // The sort keys, none until a head is clicked: no order is asked for, and the search answers with the best current
  // ability first.
  const [picked, setOrders] = useState<PlayerOrder[]>(() => restored("playerOrders", readOrders));
  useSnapshot("playerFields", () => ({ ...fields, wagePeriod }));
  useSnapshot("playerOrders", () => picked);

  // The career's favourites and the profiles it opened last: the list asks again when they change while Show keeps to
  // one of them.
  const kept = useKept();
  // Where the layout cannot tell women from men, or the game's players from the database's, the bar offers no such
  // choice, and a saved filter that made one is taken without it. The same for hiding a club when the user runs none.
  const filter = toPlayerFilter(
    {
      ...fields,
      gender: genderKnown ? fields.gender : "",
      newgens: madeByGameKnown ? fields.newgens : "",
      hideOwnClub: ownsClubs && fields.hideOwnClub,
    },
    kept,
  );
  const filterCount = countFilters(filter);
  // A sort by a hidden ability is left aside; where the list's own order is by one, the names take its place.
  const hidden = useHidden();
  const orders = picked.filter((key) => !hiddenSort(key.by, hidden));
  const defaultOrder = hiddenSort(DEFAULT_ORDER.by, hidden) ? BY_NAME : DEFAULT_ORDER;
  // The first key is what the line beside the search box names, and what a saved filter keeps.
  const order = orders[0] ?? (defaultOrder === BY_NAME ? BY_NAME : null);
  const sortBy = (by: string, add: boolean) => {
    const keys = orders.length > 0 ? orders : [defaultOrder];
    setOrders(nextSortKeys(keys, by as PlayerOrder["by"], add, FIRST_ASCENDING.has(by)));
  };
  const layout = useTableLayout(LAYOUT_KEY, PLAYER_COLUMNS, PLAYER_DEFAULT_COLUMNS, LAYOUTS);
  const sorts = orders.length > 0 ? orders : undefined;
  const asked = { filter, orders: sorts ?? (defaultOrder === BY_NAME ? [BY_NAME] : undefined) };
  // What is exported is as ever, hidden abilities and all.
  const exported = { filter, orders: sorts };
  // The players picked that go to one club, while the dialog that moves them is up.
  const [moved, setMoved] = useState<{ uid: number; name: string }[] | null>(null);
  // Rows picked several at a time, and the menu of a row, which adds to the comparison too.
  const rowMenu = useMemo(
    () => ({
      entity: "player" as const,
      name: (p: PlayerSummary) => p.name,
      comparison,
      moveSeveral: { most: MOST_MOVED, run: setMoved },
    }),
    [comparison],
  );

  return (
    <>
      <ListBrowser<PlayerSummary>
        name="players"
        command="search_players"
        requestArgs={asked}
        request={request}
        version={version}
        active={active}
        placeholder={text.search}
        summary={(total) =>
          text.summary(total, order && { by: sortedName(order.by), ascending: order.ascending })
        }
        empty={(query) => text.empty(query, filterCount > 0)}
        filterBar={
          <PlayerFilterBar
            fields={fields}
            onChange={setFields}
            active={filterCount}
            genderKnown={genderKnown}
            madeByGameKnown={madeByGameKnown}
            ownsClubs={ownsClubs}
            actions={
              <SavedFilterControls
                kind={PLAYER_FILTERS}
                fields={fields}
                order={orders[0] ?? null}
                filtered={filterCount > 0}
                onApply={(savedFields, savedOrder) => {
                  setFields(savedFields);
                  setOrders(savedOrder ? [savedOrder] : []);
                }}
              />
            }
          />
        }
        toolbarActions={(list) => (
          <>
            <ExportButton entity="player" list={list} args={exported} />
            <MassEditButton entity="player" filters={{ playerFilter: filter }} list={list} />
          </>
        )}
        footer={<ComparisonTray comparison={comparison} />}
        tableClass="player-grid"
        rowMenu={rowMenu}
        columns={{
          layout,
          orders,
          defaultOrder,
          onSort: sortBy,
          onOrders: (keys) => setOrders(keys as PlayerOrder[]),
        }}
        profile={(p, panel) => (
          <PlayerProfile player={p} version={panel.version} onClose={panel.onClose} comparison={comparison} />
        )}
      />
      {moved !== null && <MoveSeveralDialog players={moved} onClose={() => setMoved(null)} />}
    </>
  );
}

/** Drawn again only when what it is given changes, not whenever the app around it is. */
export const PlayerBrowser = memo(PlayerBrowserView);
