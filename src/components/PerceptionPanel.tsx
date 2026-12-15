import React, { useState } from 'react';
import { Camera, Crosshair, Eye, Layers, ShieldAlert } from 'lucide-react';
import { api, type ScreenDigest } from '../lib/api';

interface Props {
  digest: ScreenDigest | null;
  previewJpeg: string | null;
  onCapture: () => Promise<void>;
}

export const PerceptionPanel: React.FC<Props> = ({ digest, previewJpeg, onCapture }) => {
  const [capturing, setCapturing] = useState(false);

  const handleCapture = async () => {
    setCapturing(true);
    try {
      await onCapture();
    } finally {
      setCapturing(false);
    }
  };

  return (
    <div className="osd-scroll h-full space-y-4 p-4">
      <div className="flex items-center justify-between gap-2">
        <div className="flex items-center gap-2 text-xs font-semibold uppercase tracking-wider text-slate-300">
          <Eye className="h-3.5 w-3.5 text-sky-400" />
          Live Perception &amp; UIA Tree
        </div>
        <div className="flex gap-1.5">
          <button
            type="button"
            onClick={() => api.overlayDrawDemo('OpenSkyDive Overlay Active', 500, 320)}
            className="inline-flex items-center gap-1 rounded-lg border border-amber-500/30 bg-amber-500/10 px-2 py-1 text-[11px] font-medium text-amber-200 hover:bg-amber-500/20"
          >
            <Crosshair className="h-3 w-3" /> Test Overlay
          </button>
          <button
            type="button"
            onClick={handleCapture}
            disabled={capturing}
            className="inline-flex items-center gap-1 rounded-lg bg-sky-500/20 px-2.5 py-1 text-[11px] font-semibold text-sky-200 hover:bg-sky-500/30"
          >
            <Camera className="h-3 w-3" /> {capturing ? 'Capturing...' : 'Capture'}
          </button>
        </div>
      </div>

      {previewJpeg ? (
        <div className="overflow-hidden rounded-xl border border-slate-800 bg-black">
          <img
            src={`data:image/jpeg;base64,${previewJpeg}`}
            alt="Live desktop capture (RAM-only)"
            className="block aspect-video w-full object-contain"
          />
        </div>
      ) : (
        <div className="flex aspect-video items-center justify-center rounded-xl border border-dashed border-slate-800 bg-slate-950/60 text-xs text-slate-500">
          Click Capture to inspect live desktop + UI Automation tree
        </div>
      )}

      {digest && (
        <>
          <div className="grid grid-cols-2 gap-2 rounded-xl border border-slate-800 bg-slate-900/60 p-3 text-[11px]">
            <div>
              <span className="text-slate-500">Focused App:</span>{' '}
              <span className="font-medium text-white">{digest.focused_app}</span>
            </div>
            <div>
              <span className="text-slate-500">Resolution:</span>{' '}
              <span className="font-mono text-slate-200">
                {digest.width_px}×{digest.height_px}
              </span>
            </div>
            <div className="col-span-2 truncate">
              <span className="text-slate-500">Window:</span>{' '}
              <span className="text-slate-300">{digest.focused_window}</span>
            </div>
            <div>
              <span className="text-slate-500">Dirty Tiles:</span>{' '}
              <span className="text-sky-300">{(digest.dirty_ratio * 100).toFixed(0)}%</span>
            </div>
            <div>
              <span className="text-slate-500">Settle:</span>{' '}
              <span className={digest.settled ? 'text-emerald-300' : 'text-amber-300'}>
                {digest.settled ? 'Settled' : 'Animating'}
              </span>
            </div>
          </div>

          {digest.redacted_windows.length > 0 && (
            <div className="flex items-center gap-2 rounded-lg border border-rose-500/30 bg-rose-500/10 px-3 py-2 text-[11px] text-rose-200">
              <ShieldAlert className="h-3.5 w-3.5 shrink-0" />
              Redacted sensitive windows: {digest.redacted_windows.join(', ')}
            </div>
          )}

          <div>
            <div className="mb-2 flex items-center gap-1.5 text-[11px] font-semibold uppercase tracking-wider text-slate-400">
              <Layers className="h-3 w-3 text-indigo-400" />
              Interactive Elements ({digest.elements.length})
            </div>
            <div className="space-y-1">
              {digest.elements.map((el) => (
                <button
                  key={el.id}
                  type="button"
                  onClick={() =>
                    api.overlayDrawDemo(
                      `${el.id}: ${el.name}`,
                      (el.bounds[0] + el.bounds[2]) / 2,
                      (el.bounds[1] + el.bounds[3]) / 2,
                    )
                  }
                  className="flex w-full items-center justify-between gap-2 rounded-lg border border-slate-800/80 bg-slate-900/40 px-2.5 py-1.5 text-left text-[11px] hover:border-sky-500/40"
                >
                  <div className="min-w-0 truncate">
                    <span className="mr-1.5 font-mono text-sky-400">{el.id}</span>
                    <span className="mr-1.5 rounded bg-slate-800 px-1 text-[10px] text-slate-400">{el.role}</span>
                    <span className="text-slate-200">{el.name}</span>
                  </div>
                  {el.supports_invoke && (
                    <span className="shrink-0 rounded bg-emerald-500/15 px-1.5 py-0.5 text-[9px] font-medium text-emerald-300">
                      UIA
                    </span>
                  )}
                </button>
              ))}
            </div>
          </div>
        </>
      )}
    </div>
  );
};
