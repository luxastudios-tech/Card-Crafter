import type { ReactNode } from "react";
import { Cta } from "./bits";

/** A question over everything, with its answer on the right. */
export function Ask({ title, text, yes, onYes, onNo, children }: { title: string; text: string; yes: string; onYes: () => void; onNo: () => void; children?: ReactNode }) {
  return (
    <div className="hub-veil" onClick={(e) => e.target === e.currentTarget && onNo()} onKeyDown={(e) => e.key === "Escape" && onNo()}>
      <div className="hub-box ask" role="dialog" aria-modal="true" aria-label={title}>
        <h2>{title}</h2>
        <p className="hub-text">{text}</p>
        {children}
        <div className="hub-row end">
          <button type="button" className="hub-cta" autoFocus onClick={onNo}>
            Not now
          </button>
          <Cta hot onClick={onYes}>
            {yes}
          </Cta>
        </div>
      </div>
    </div>
  );
}
