// What the parts of a package say in words, before and beside what they change in the save on show (see `PackageView`):
// whom each is for, and what it does.

import { formatNumber } from "./format";
import { intlLocale, strings } from "./i18n";
import { fieldLabel, packageText as text } from "./labels";
import { limitWord, ruleTitle } from "./squadRules";
import { templateLine } from "./templateWords";
import type {
  EditEntity,
  EditField,
  PackageEachPart,
  PackageGroupPart,
  PackagePart,
  PackageRulePart,
  Whom,
} from "./types";

/** What a part says for every limit on foreign players, in place of one kind of rule (`FOREIGNERS` in packages.rs). */
const FOREIGNERS = "foreigners";

/** A count no squad comes to: the game's own lists have it where there is no limit. */
const NO_LIMIT = 99;

/** How many names, and how many fields, a line says before it only counts them. */
const NAMES_SAID = 3;
const FIELDS_SAID = 5;

export const isRulePart = (part: PackagePart): part is PackageRulePart => "competition" in part;
export const isEachPart = (part: PackagePart): part is PackageEachPart => "each" in part;

/** What a part changes something of. */
export const partEntity = (part: PackagePart): EditEntity => (isRulePart(part) ? "competition" : part.entity);

/** The first of `names`, and how many more there are: "Arda Güler, Kenan Yıldız, Ferdi Kadıoğlu and 12 more". */
export function firstOf(names: readonly string[], said = NAMES_SAID): string {
  const first = names.slice(0, said).join(", ");
  return names.length > said ? text.more(first, names.length - said) : first;
}

const named = (list: readonly { uid: number; name?: string }[]) => firstOf(list.map(({ uid, name }) => name || `#${uid}`));

/** "Clubs · Türkiye · top division". */
function whomText(entity: EditEntity, whom: Whom): string {
  return [
    text.kinds[entity],
    whom.women === undefined ? null : whom.women ? text.women : text.men,
    whom.myClubs ? text.myClubs : null,
    ...[whom.nations, whom.leagues, whom.clubs].map((list) => (list?.length ? named(list) : null)),
    whom.division === undefined ? null : text.divisions[whom.division],
  ]
    .filter((words) => words !== null)
    .join(" · ");
}

/** Whom, or which competition, a part is for: what heads it. */
export function partTitle(part: PackagePart): string {
  if (isRulePart(part)) {
    return part.competition.name || `#${part.competition.uid}`;
  }
  return isEachPart(part) ? named(part.each) : whomText(part.entity, (part as PackageGroupPart).among ?? {});
}

function ruleLine(part: PackageRulePart): string {
  const value = part.atMost ?? part.atLeast ?? 0;
  const numbered = /^kind(\d+)$/.exec(part.rule);
  const what =
    part.rule === FOREIGNERS ? text.foreigners : ruleTitle(numbered ? null : part.rule, Number(numbered?.[1] ?? 0));
  const count = `${what}: ${limitWord(part.atMost === undefined ? 1 : -1).toLocaleLowerCase(intlLocale)} ${formatNumber(value)}`;
  return [
    part.rule === FOREIGNERS && value >= NO_LIMIT ? text.noLimit : count,
    part.teamsFrom?.name,
    part.season && strings.competitions.seasons[part.season],
  ]
    .filter(Boolean)
    .join(" · ");
}

/** What a part does, in a line; `fields` is the field table of what it changes. */
export function partLine(part: PackagePart, fields: ReadonlyMap<string, EditField>): string {
  if (isRulePart(part)) {
    return ruleLine(part);
  }
  if (!isEachPart(part)) {
    return templateLine(part, fields);
  }
  // The values given to most of them first.
  const counts = new Map<string, number>();
  for (const key of part.each.flatMap((one) => Object.keys(one.values))) {
    counts.set(key, (counts.get(key) ?? 0) + 1);
  }
  const keys = [...counts].sort((a, b) => b[1] - a[1]).map(([key]) => key);
  return firstOf(keys.map((key) => fieldLabel(part.entity, key)), FIELDS_SAID);
}

/** A package in one line, for the list of those kept: whom its parts are for, and what it does where it has one. */
export function packageLine(
  parts: readonly PackagePart[],
  tables: ReadonlyMap<EditEntity, ReadonlyMap<string, EditField>>,
): string {
  const [first, ...more] = parts;
  const line = more.length === 0 && first && partLine(first, tables.get(partEntity(first)) ?? new Map());
  return line ? `${partTitle(first)} · ${line}` : [...new Set(parts.map(partTitle))].join(", ");
}
