import React, { useEffect, useState } from 'react';
import ReactDOM from 'react-dom/client';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { api, type ConductorEvent, type GhostCursorEvent, type OverlayShape } from './lib/api';
import './index.css';

function OverlayApp() {
  const [shapes, setShapes] = useState<OverlayShape[]>([]);
  const [cursor, setCursor] = useState<GhostCursorEvent | null>(null);
  const [caption, setCaption] = useState<string | null>(null);

  useEffect(() => {
    if (shapes.length === 0 && !cursor && !caption) {
      getCurrentWindow().hide().catch(() => {});
    }
  }, [shapes.length, cursor, caption]);

  useEffect(() => {
    let captionTimer: ReturnType<typeof setTimeout> | null = null;
    const unlisten = api.onConductorEvent((ev: ConductorEvent) => {
      if (ev.type === 'overlay_add') {
        setShapes((prev) => [...prev.filter((s) => s.id !== ev.shape.id), ev.shape]);
        setTimeout(() => {
          setShapes((prev) => prev.filter((s) => s.id !== ev.shape.id));
        }, ev.shape.ttl_ms || 4500);
      } else if (ev.type === 'overlay_clear') {
        if (ev.id) setShapes((prev) => prev.filter((s) => s.id !== ev.id));
        else setShapes([]);
      } else if (ev.type === 'ghost_cursor') {
        setCursor(ev.cursor.visible ? ev.cursor : null);
      } else if (ev.type === 'hud_caption') {
        setCaption(ev.text);
        if (captionTimer) clearTimeout(captionTimer);
        captionTimer = setTimeout(() => setCaption(null), 5000);
      }
    });
    return () => {
      if (captionTimer) clearTimeout(captionTimer);
      unlisten.then((f) => f());
    };
  }, []);

  return (
    <div
      style={{
        position: 'fixed',
        inset: 0,
        pointerEvents: 'none',
        background: 'transparent',
        overflow: 'hidden',
      }}
    >
      {/* Live Top-Center Glassmorphic Action Caption */}
      {caption && (
        <div
          style={{
            position: 'fixed',
            top: 22,
            left: '50%',
            transform: 'translateX(-50%)',
            background: 'rgba(8, 12, 22, 0.84)',
            border: '1px solid rgba(56, 189, 248, 0.45)',
            borderRadius: 9999,
            padding: '8px 18px',
            color: '#e2e8f0',
            fontSize: 13,
            fontWeight: 500,
            boxShadow: '0 8px 30px rgba(0, 0, 0, 0.45)',
            backdropFilter: 'blur(12px)',
          }}
        >
          {caption}
        </div>
      )}

      {/* Animated Annotations (Circles, Boxes, Labels) */}
      {shapes.map((s) => {
        const leftPct = `${s.x / 10}%`;
        const topPct = `${s.y / 10}%`;
        return (
          <div
            key={s.id}
            style={{
              position: 'fixed',
              left: leftPct,
              top: topPct,
              transform: 'translate(-50%, -50%)',
            }}
          >
            <div
              className="osd-pulse-ring"
              style={{
                width: s.w || 64,
                height: s.h || 64,
                borderRadius: s.shape === 'box' ? 12 : 9999,
                border: `3px solid ${s.color || '#38BDF8'}`,
                boxShadow: `0 0 24px ${s.color || '#38BDF8'}88`,
                position: 'absolute',
                left: 0,
                top: 0,
              }}
            />
            {s.label && (
              <div
                style={{
                  position: 'absolute',
                  top: (s.h || 64) / 2 + 8,
                  left: 0,
                  transform: 'translateX(-50%)',
                  whiteSpace: 'nowrap',
                  background: 'rgba(8, 12, 22, 0.9)',
                  border: `1px solid ${s.color || '#38BDF8'}`,
                  color: '#fff',
                  fontSize: 12,
                  fontWeight: 600,
                  padding: '4px 10px',
                  borderRadius: 8,
                }}
              >
                {s.label}
              </div>
            )}
          </div>
        );
      })}

      {/* Agent Ghost Cursor Ring */}
      {cursor && (
        <div
          style={{
            position: 'fixed',
            left: `${cursor.x / 10}%`,
            top: `${cursor.y / 10}%`,
            width: cursor.clicking ? 38 : 28,
            height: cursor.clicking ? 38 : 28,
            transform: 'translate(-50%, -50%)',
            borderRadius: 9999,
            border: `2.5px solid ${cursor.color}`,
            background: cursor.clicking ? `${cursor.color}44` : `${cursor.color}18`,
            boxShadow: `0 0 18px ${cursor.color}`,
            transition: 'width 80ms ease, height 80ms ease',
          }}
        />
      )}
    </div>
  );
}

ReactDOM.createRoot(document.getElementById('overlay-root')!).render(<OverlayApp />);
