// The TronicCAD library (the base library that comes with the program) in the
// part list: one group per reference designator, its parts loaded when the
// group opens. Groups with very many parts, such as "U", are divided further
// by the library each part was converted from.
import { ReactNode, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { backend, BaseGroup, BasePart } from "../api/backend";
import { DESIGNATORS, POWER_PREFIX } from "./designators";

/** Groups with more parts than this are divided by origin library. */
export const SPLIT_AT = 300;

/** Designators without a name of their own share this group. */
export const OTHER = "?";

/** A group of the list: one designator, or all designators without a name. */
export interface ListedGroup {
  prefix: string;
  designators: string[];
  count: number;
}

/**
 * The groups to list: named designators sorted by letter, then the others
 * together, power symbols last.
 */
export function listedGroups(groups: BaseGroup[]): ListedGroup[] {
  const named = new Map<string, ListedGroup>();
  for (const { designator, count } of groups) {
    const known = designator === POWER_PREFIX || (DESIGNATORS as readonly string[]).includes(designator);
    const prefix = known ? designator : OTHER;
    const group = named.get(prefix) ?? { prefix, designators: [], count: 0 };
    group.designators.push(designator);
    group.count += count;
    named.set(prefix, group);
  }
  const rank = (prefix: string) => (prefix === POWER_PREFIX ? 2 : prefix === OTHER ? 1 : 0);
  return [...named.values()].sort((a, b) => rank(a.prefix) - rank(b.prefix) || a.prefix.localeCompare(b.prefix, "en"));
}

/** Parts by the library they came from, libraries sorted by name. */
export function byLibrary(parts: BasePart[]): [string, BasePart[]][] {
  const libraries = new Map<string, BasePart[]>();
  for (const part of parts) libraries.set(part.library, [...(libraries.get(part.library) ?? []), part]);
  return [...libraries.entries()].sort(([a], [b]) => a.localeCompare(b, "en"));
}

/** The parts of one group, loaded when it is shown. */
export function BaseGroupParts(props: { designators: string[]; partButton: (part: BasePart) => ReactNode }) {
  const { t } = useTranslation();
  const [parts, setParts] = useState<BasePart[] | null>(null);
  const [opened, setOpened] = useState<Set<string>>(new Set());
  const key = props.designators.join(" ");
  useEffect(() => {
    let active = true;
    setParts(null);
    backend.sources
      .baseGroup(key.split(" "))
      .then((found) => active && setParts(found))
      .catch(() => active && setParts([]));
    return () => {
      active = false;
    };
  }, [key]);
  if (parts === null) return <p className="muted">{t("library.browseLoading")}</p>;
  const list = (entries: BasePart[]) => (
    <ul>
      {entries.map((part) => (
        <li key={part.id}>{props.partButton(part)}</li>
      ))}
    </ul>
  );
  if (parts.length <= SPLIT_AT) return list(parts);
  const toggle = (library: string) =>
    setOpened((current) => {
      const next = new Set(current);
      if (next.has(library)) next.delete(library);
      else next.add(library);
      return next;
    });
  return (
    <ul className="source-tree">
      {byLibrary(parts).map(([library, entries]) => (
        <li key={library}>
          <button type="button" className="tree-toggle" aria-expanded={opened.has(library)} onClick={() => toggle(library)}>
            {library} <small className="muted">{entries.length}</small>
          </button>
          {opened.has(library) && list(entries)}
        </li>
      ))}
    </ul>
  );
}
