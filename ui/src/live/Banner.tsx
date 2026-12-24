// Banners: a picture or a color with words on it and a countdown. The strip
// at the top of a shop shows one after the other.
import { useEffect, useState, type CSSProperties, type ReactNode } from "react";
import { assetUrl } from "../api/client";
import { motionOn } from "../frontend/motion";
import { clock } from "../shop/dates";
import type { ShownBanner } from "./model";
import type { Banner } from "./types";

/** "2 days 4 hours" until the end of the day; seconds count on the last day. */
export function leftUntil(until: string, now = clock()): string | null {
  const [y, m, d] = until.split("-").map(Number);
  const s = Math.floor((new Date(y, m - 1, d + 1).getTime() - now.getTime()) / 1000);
  if (!Number.isFinite(s) || s <= 0) return null;
  const of = (n: number, unit: string) => `${n} ${unit}${n === 1 ? "" : "s"}`;
  const days = Math.floor(s / 86400);
  const hours = Math.floor((s % 86400) / 3600);
  if (days) return hours ? `${of(days, "day")} ${of(hours, "hour")}` : of(days, "day");
  const two = (n: number) => String(n).padStart(2, "0");
  return `${hours}:${two(Math.floor((s % 3600) / 60))}:${two(s % 60)}`;
}

export function Countdown({ until, before = "Ends in" }: { until: string; before?: string }) {
  const [, tick] = useState(0);
  useEffect(() => {
    const t = setInterval(() => tick((n) => n + 1), 1000);
    return () => clearInterval(t);
  }, []);
  const left = leftUntil(until);
  return (
    <span className="live-countdown" role="timer">
      {left ? `${before} ${left}` : "Over"}
    </span>
  );
}

export function BannerView({ banner: b, until, children, className = "", before }: { banner: Banner; until?: string; children?: ReactNode; className?: string; /** Said before the time that is left. */ before?: string }) {
  return (
    <div className={`live-banner${b.imageAssetId ? " with-image" : ""} ${className}`} style={b.color ? ({ "--banner": b.color } as CSSProperties) : undefined}>
      {b.imageAssetId && <img src={assetUrl(b.imageAssetId)} alt="" draggable={false} />}
      <div className="live-banner-words">
        {b.title && <strong className="heading">{b.title}</strong>}
        {b.text && <span>{b.text}</span>}
        {until && <Countdown until={until} before={before} />}
      </div>
      {children && <div className="live-banner-action">{children}</div>}
    </div>
  );
}

const SHOWN_MS = 7000;

export function BannerStrip({ banners, action }: { banners: ShownBanner[]; action: (b: ShownBanner) => ReactNode }) {
  const [at, setAt] = useState(0);
  const [held, setHeld] = useState(false);
  const n = banners.length;
  const now = n ? at % n : 0;
  useEffect(() => {
    if (n < 2 || held || !motionOn()) return;
    const t = setTimeout(() => setAt((x) => (x + 1) % n), SHOWN_MS);
    return () => clearTimeout(t);
  }, [n, held, at]);
  if (!n) return null;
  const b = banners[now];
  return (
    <section className="live-strip" aria-label="Featured" onPointerEnter={() => setHeld(true)} onPointerLeave={() => setHeld(false)} onFocus={() => setHeld(true)} onBlur={() => setHeld(false)}>
      <BannerView key={b.id} banner={b.banner} until={b.until}>
        {action(b)}
      </BannerView>
      {n > 1 && (
        <div className="live-dots" role="group" aria-label="Banners">
          {banners.map((x, i) => (
            <button key={x.id} type="button" aria-label={`Banner ${i + 1}${x.banner.title ? `: ${x.banner.title}` : ""}`} aria-pressed={i === now} onClick={() => setAt(i)} />
          ))}
        </div>
      )}
    </section>
  );
}
