// PDFs from the user's libraries that fit a placed part; a click links one.
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { backend } from "../api/backend";
import type { SheetSuggestion } from "../library/types";

const SHOWN = 3;

export function DatasheetOffer(props: { names: string[]; onChoose: (path: string) => void }) {
  const { t } = useTranslation();
  const names = JSON.stringify(props.names);
  const [found, setFound] = useState<SheetSuggestion[]>([]);
  useEffect(() => {
    let live = true;
    setFound([]);
    // Only an offer: without it the part is edited as before.
    backend.datasheets
      .suggestions(JSON.parse(names) as string[])
      .then((list) => live && setFound(list))
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, [names]);
  if (found.length === 0) return null;
  return (
    <div className="datasheet-offer" data-testid="datasheet-offer">
      <span className="muted">{t("datasheets.offer")}</span>
      {found.slice(0, SHOWN).map((sheet) => (
        <button key={sheet.path} type="button" title={sheet.path} aria-label={t("datasheets.use", { name: sheet.name })} onClick={() => props.onChoose(sheet.path)}>
          {sheet.name}
        </button>
      ))}
    </div>
  );
}
