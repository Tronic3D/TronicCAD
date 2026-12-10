// The proposals of the autorouter side by side, at the right of the board.
// A click shows one on the board, a double click or "Accept" takes it over.
import { useTranslation } from "react-i18next";
import { RouteProposal } from "./types";

/** How many connections a proposal makes. */
export const doneOf = (proposal: RouteProposal) => proposal.result.total - Math.min(proposal.result.remaining.length, proposal.result.total);

export function RouterProposals(props: {
  proposals: RouteProposal[];
  chosen: number;
  mmText: (nm: number) => string;
  onChoose: (index: number) => void;
  onAccept: (index: number) => void;
  onDiscard: () => void;
}) {
  const { t } = useTranslation();
  const current = props.proposals[props.chosen];
  return (
    <aside className="route-proposals" aria-label={t("pcb.router.proposals")}>
      <h2>{t("pcb.router.proposals")}</h2>
      <p className="muted">{t("pcb.router.proposalsHint")}</p>
      <ul role="listbox" aria-label={t("pcb.router.proposals")}>
        {props.proposals.map((proposal, index) => (
          <li
            key={proposal.strategy}
            role="option"
            tabIndex={0}
            aria-selected={index === props.chosen}
            className={index === props.chosen ? "route-proposal route-proposal-chosen" : "route-proposal"}
            onClick={() => props.onChoose(index)}
            onDoubleClick={() => props.onAccept(index)}
            onKeyDown={(event) => {
              if (event.key === "Enter") props.onAccept(index);
              else if (event.key === " ") {
                event.preventDefault();
                props.onChoose(index);
              }
            }}
          >
            <strong>
              {index + 1}. {t(`pcb.router.strategy.${proposal.strategy}`)}
            </strong>
            <span>{t("pcb.router.connections", { done: doneOf(proposal), total: proposal.result.total })}</span>
            <span>
              {t("pcb.router.vias", { count: proposal.result.vias.length })} · {props.mmText(proposal.length)}
            </span>
            {proposal.result.remaining.length > 0 && (
              <span className="route-open">{t("pcb.router.open", { nets: [...new Set(proposal.result.remaining.map((wire) => wire.net))].join(", ") })}</span>
            )}
            {(proposal.result.cancelled || proposal.result.timed_out) && (
              <span className="muted">{proposal.result.cancelled ? t("pcb.router.cancelled") : t("pcb.router.timedOut")}</span>
            )}
          </li>
        ))}
      </ul>
      <div className="route-actions">
        <button type="button" onClick={props.onDiscard}>
          {t("pcb.router.discard")}
        </button>
        <button type="button" className="primary" disabled={!current || current.result.tracks.length === 0} onClick={() => props.onAccept(props.chosen)}>
          {t("pcb.router.accept")}
        </button>
      </div>
    </aside>
  );
}
