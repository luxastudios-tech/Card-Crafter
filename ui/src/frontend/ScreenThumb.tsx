// A small picture of a screen, drawn by the real renderer and standing still.
import { memo } from "react";
import type { FrontEnd, Screen } from "../api/types";
import { applyStyle } from "../render/gameStyle";
import { FrontRoot, ScreenView, type FrontHost } from "./ScreenRenderer";

export const ScreenThumb = memo(function ScreenThumb({ screen, front, host, picked, onPick }: { screen: Screen; front: FrontEnd; host: FrontHost; picked?: boolean; /** For the mouse; the button with its name beside it is for everyone. */ onPick?: () => void }) {
  const styled = applyStyle({ ...front, screens: [screen] }, host.snap.rules.style);
  const { showMenu, ...plain } = styled.screens![0];
  return (
    <div className={`screen-thumb${picked ? " picked" : ""}`} aria-hidden onClick={onPick}>
      <div inert>
        <FrontRoot front={styled} className="front-still">
          <ScreenView screen={showMenu ? styled.screens![0] : plain} front={{ ...styled, screens: front.screens }} host={{ ...host, designing: true, snap: { ...host.snap, rules: { ...host.snap.rules, frontEnd: front } } }} />
        </FrontRoot>
      </div>
    </div>
  );
});
