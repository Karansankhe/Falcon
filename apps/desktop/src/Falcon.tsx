import { useEffect, useState } from "react";

export type Mood = "idle" | "working" | "asking" | "listening" | "paused" | "done" | "failed";

/**
 * The mascot, drawn as separate parts so each can move on its own. The CSS in
 * falcon.css animates them by mood; only the gaze is driven from here.
 */
export function Falcon({ mood, size = 160, flying = false }: { mood: Mood; size?: number; flying?: boolean }) {
  const [gaze, setGaze] = useState({ x: 0, y: 0 });

  // Glance somewhere new now and then; while working, read along the "screen".
  useEffect(() => {
    let line = 0;
    const timer = setInterval(
      () => {
        if (mood === "working") {
          line = (line + 1) % 4;
          setGaze({ x: [-4, -1, 2, 4][line]!, y: 4 });
        } else if (mood === "idle") {
          setGaze(Math.random() < 0.5 ? { x: 0, y: 0 } : { x: Math.random() * 8 - 4, y: Math.random() * 4 - 2 });
        } else {
          setGaze({ x: 0, y: 0 });
        }
      },
      mood === "working" ? 420 : 1600,
    );
    return () => clearInterval(timer);
  }, [mood]);

  const happy = mood === "done";
  const asleep = mood === "paused";

  return (
    <div className={`falcon ${mood} ${flying ? "flying" : ""}`} style={{ width: size }} aria-hidden="true">
      <svg viewBox="0 0 200 220">
        <ellipse className="shadow" cx="100" cy="208" rx="52" ry="7" />
        <g className="whole">
          <path className="tail" d="M132 168 q34 8 42 30 q-28 2 -48 -12 z" />
          <g className="feet">
            <path d="M80 188 v12 M80 200 l-11 6 M80 200 v8 M80 200 l11 6" />
            <path d="M120 188 v12 M120 200 l-11 6 M120 200 v8 M120 200 l11 6" />
          </g>

          <g className="breath">
            <path className="body" d="M100 28 C150 28 170 72 168 118 C166 168 140 194 100 194 C60 194 34 168 32 118 C30 72 50 28 100 28 Z" />
            <path className="belly" d="M100 112 C130 112 146 134 144 156 C142 180 124 192 100 192 C76 192 58 180 56 156 C54 134 70 112 100 112 Z" />
            <path className="freckles" d="M80 150 v5 M96 162 v5 M112 149 v5 M124 166 v5 M88 176 v5 M108 176 v5" />

            <g className="head">
              <path className="tuft" d="M92 32 q2 -20 14 -22 q-4 10 0 14 q6 -10 14 -8 q-10 8 -10 18 z" />
              <path className="face" d="M100 66 C112 50 150 52 154 86 C158 120 128 136 100 136 C72 136 42 120 46 86 C50 52 88 50 100 66 Z" />
              <path className="stripe" d="M58 96 q-6 22 10 34 q-2 -18 6 -28 z M142 96 q6 22 -10 34 q2 -18 -6 -28 z" />

              {[76, 124].map((x) => (
                <g key={x} className="eye" style={{ transformOrigin: `${x}px 90px` }}>
                  {happy || asleep ? (
                    <path className="shut" d={happy ? `M${x - 12} 94 q12 -16 24 0` : `M${x - 12} 90 q12 10 24 0`} />
                  ) : (
                    <>
                      <ellipse className="white" cx={x} cy="90" rx="17" ry="19" />
                      <g className="pupil" style={{ transform: `translate(${gaze.x}px, ${gaze.y}px)` }}>
                        <circle className="iris" cx={x} cy="92" r="12" />
                        <circle className="dot" cx={x} cy="92" r="7" />
                        <circle className="shine" cx={x + 4} cy="86" r="4" />
                        <circle className="shine" cx={x - 4} cy="97" r="1.8" />
                      </g>
                    </>
                  )}
                </g>
              ))}
              <path className="brow left" d="M62 66 q12 -8 26 -2" />
              <path className="brow right" d="M112 64 q14 -6 26 2" />
              <ellipse className="cheek" cx="58" cy="112" rx="9" ry="6" />
              <ellipse className="cheek" cx="142" cy="112" rx="9" ry="6" />

              <g className="beak">
                <path className="lower" d="M89 112 q11 18 22 0 z" />
                <path className="upper" d="M82 106 q18 -14 36 0 q-6 4 -12 6 q-2 8 -6 10 q-4 -2 -6 -10 q-6 -2 -12 -6 z" />
              </g>

              <g className="goggles">
                <path className="strap" d="M44 62 Q100 30 156 62" />
                <circle cx="78" cy="45" r="15" />
                <circle cx="122" cy="45" r="15" />
                <path className="glint" d="M71 41 q4 -6 10 -6 M115 41 q4 -6 10 -6" />
              </g>
              <g className="headset">
                <circle cx="160" cy="92" r="8" />
                <path d="M160 100 q-4 22 -30 22" />
                <circle className="light" cx="129" cy="122" r="4" />
              </g>
            </g>

            <path className="scarf-end" d="M142 138 q26 -6 38 6 q-14 2 -16 8 q10 4 12 14 q-22 -4 -36 -18 z" />
            <path className="scarf" d="M48 128 q52 26 104 0 q4 14 -6 20 q-20 10 -40 24 q-24 -16 -46 -24 q-14 -8 -12 -20 z" />

            {mood === "working" && !flying && (
              <g className="laptop">
                <path className="screen" d="M66 150 h68 l6 34 h-80 z" />
                <path className="base" d="M52 184 h96 q0 8 -8 8 h-80 q-8 0 -8 -8 z" />
                <circle className="logo" cx="100" cy="167" r="5" />
              </g>
            )}

            <path className="wing left" d="M38 108 C14 122 12 156 26 172 C28 164 34 162 36 166 C38 158 44 156 48 160 C58 146 56 122 38 108 Z" />
            <path className="wing right" d="M162 108 C186 122 188 156 174 172 C172 164 166 162 164 166 C162 158 156 156 152 160 C142 146 144 122 162 108 Z" />
          </g>
        </g>

        {mood === "listening" && <path className="waves" d="M176 76 q10 16 0 32 M186 68 q18 24 0 48" />}
        {mood === "asking" && (
          <text className="mark" x="172" y="44">
            ?
          </text>
        )}
        {asleep && (
          <text className="zzz" x="156" y="42">
            z z z
          </text>
        )}
        {happy &&
          Array.from({ length: 14 }, (_, i) => (
            <rect
              key={i}
              className="confetti"
              x={96}
              y={70}
              width="7"
              height="10"
              rx="2"
              style={{ "--x": `${Math.cos(i * 0.45) * 95}px`, "--y": `${Math.sin(i * 0.45) * 80 - 20}px` } as React.CSSProperties}
            />
          ))}
      </svg>
    </div>
  );
}

export function moodFor(kind: string | undefined): Mood {
  if (kind === "done") return "done";
  if (kind === "failed" || kind === "error") return "failed";
  if (kind === "question") return "asking";
  if (kind === "stopped") return "paused";
  return "working";
}

/** An event in words a person wants to read: the model's plan, not its JSON. */
export function friendly(kind: string, text: string): string {
  if (kind !== "action") return text;
  const plan = /"plan"\s*:\s*"((?:[^"\\]|\\.)*)/.exec(text)?.[1];
  return plan ? plan.replace(/\\"/g, '"') : text;
}
