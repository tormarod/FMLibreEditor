import { memo, useContext, useMemo, useState } from "react";
import {
  nextSortKeys,
  PLAYER_COLUMNS,
  PLAYER_DEFAULT_COLUMNS,
  playerColumns,
  playerLayouts,
  readSortKeys,
  sortName,
  useTableLayout,
  type LayoutKind,
  type PlayerOffer,
} from "./columns";
import { ComparisonTray } from "./Comparison";
import { ExportButton } from "./ExportDialog";
import { useKept } from "./kept";
import { playerListText } from "./labels";
import { ListBrowser, type ListRequest } from "./ListBrowser";
import { MassEditButton } from "./MassEditDialog";
import { MOST_MOVED, MoveSeveralDialog } from "./MoveSeveralDialog";
import { countFilters, offeredFields, PlayerFilterBar, toPlayerFilter, type PlayerFilterFields } from "./PlayerFilters";
import { PlayerProfile } from "./PlayerProfile";
import { useRealistic } from "./realistic";
import { restored, useSnapshot } from "./restore";
import { SavedFilterControls } from "./SavedFilterControls";
import { playerFilters, readFields, readOrder } from "./savedFilters";
import type { PlayerOrder, PlayerSummary } from "./types";
import type { Comparison } from "./useComparison";
import { EditorContext } from "./useProfileEditing";
import { wagePeriod } from "./wagePeriod";

const text = playerListText;

/** What the list is in until a column head is clicked: the best players first. */
const DEFAULT_ORDER: PlayerOrder = { by: "currentAbility", ascending: false };

/** The columns whose first click sorts from A to Z or from the earliest date; the numbers start with the highest. */
const FIRST_ASCENDING: ReadonlySet<string> = new Set(["name", "nation", "club", "contractExpires", "fullName"]);

/** Where the layout of the list's columns is kept (see columns.tsx). */
const LAYOUT_KEY = "fmlibre.table.players";

/** Where the layouts the user saves under a name are kept. */
const LAYOUTS_KEY = "fmlibre.layouts.players";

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
  const [given, setFields] = useState<PlayerFilterFields>(() => restored("playerFields", readFields));
  // The sort keys, none until a head is clicked: no order is asked for, and the search answers with the best current
  // ability first.
  const [asked, setOrders] = useState<PlayerOrder[]>(() => restored("playerOrders", readOrders));
  useSnapshot("playerFields", () => ({ ...given, wagePeriod }));
  useSnapshot("playerOrders", () => asked);

  // The career's favourites and the profiles it opened last: the list asks again when they change while Show keeps to
  // one of them.
  const kept = useKept();
  // What there is to filter by, to sort by and to show: not all of it is read in every version of the game, and a
  // realistic career keeps some of it from the user. What was asked of the rest waits until it can be offered again.
  const { readsSeasons: seasons, readsScouts: scouts } = useContext(EditorContext);
  const { hidePotential, hideHidden, ranges } = useRealistic();
  const offer = useMemo(
    (): PlayerOffer => ({ seasons, scouts, potential: !hidePotential, hidden: !hideHidden, ranges }),
    [seasons, scouts, hidePotential, hideHidden, ranges],
  );
  const columns = useMemo(() => playerColumns(offer), [offer]);
  const layouts = useMemo((): LayoutKind => ({ storageKey: LAYOUTS_KEY, ready: playerLayouts(offer) }), [offer]);
  const fields = offeredFields(given, offer);
  const orders = asked.filter(({ by }) => columns.some((column) => column.sort === by));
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
  // The first key is what the line beside the search box names, and what a saved filter keeps.
  const order = orders[0] ?? null;
  const sortBy = (by: string, add: boolean) => {
    const keys = orders.length > 0 ? orders : [DEFAULT_ORDER];
    setOrders(nextSortKeys(keys, by as PlayerOrder["by"], add, FIRST_ASCENDING.has(by)));
  };
  const layout = useTableLayout(LAYOUT_KEY, PLAYER_COLUMNS, PLAYER_DEFAULT_COLUMNS, layouts, columns);
  const args = { filter, orders: orders.length > 0 ? orders : undefined };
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
        requestArgs={args}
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
            offer={offer}
            actions={
              <SavedFilterControls
                kind={playerFilters(offer.potential)}
                fields={fields}
                order={order}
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
            <ExportButton entity="player" list={list} args={args} />
            <MassEditButton entity="player" filters={{ playerFilter: filter }} list={list} />
          </>
        )}
        footer={<ComparisonTray comparison={comparison} />}
        tableClass="player-grid"
        rowMenu={rowMenu}
        columns={{
          layout,
          orders,
          defaultOrder: DEFAULT_ORDER,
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
