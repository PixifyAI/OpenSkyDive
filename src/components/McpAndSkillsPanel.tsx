import React, { useEffect, useState } from 'react';
import { Plug, BookOpen, Brain, Plus, Play, Trash2, RefreshCw } from 'lucide-react';
import { api, type McpServerEntry, type MemoryNote, type SkillEntry } from '../lib/api';

interface Props {
  onRunSkillPrompt: (prompt: string) => void;
}

export const McpAndSkillsPanel: React.FC<Props> = ({ onRunSkillPrompt }) => {
  const [servers, setServers] = useState<McpServerEntry[]>([]);
  const [skills, setSkills] = useState<SkillEntry[]>([]);
  const [memories, setMemories] = useState<MemoryNote[]>([]);
  const [mcpJson, setMcpJson] = useState(
    '{\n  "mcpServers": {\n    "filesystem": {\n      "command": "npx.cmd",\n      "args": ["-y", "@modelcontextprotocol/server-filesystem", "."]\n    }\n  }\n}',
  );
  const [memKey, setMemKey] = useState('');
  const [memVal, setMemVal] = useState('');
  const [status, setStatus] = useState<string | null>(null);

  const loadAll = async () => {
    const [s, sk, mem] = await Promise.all([
      api.listMcpServers(),
      api.listSkills(),
      api.listMemories(),
    ]);
    setServers(s);
    setSkills(sk);
    setMemories(mem);
  };

  useEffect(() => {
    loadAll();
  }, []);

  const totalMcpTokens = servers.reduce((acc, s) => acc + (s.enabled ? s.estimated_tokens : 0), 0);

  return (
    <div className="osd-scroll h-full space-y-6 p-6">
      {status && (
        <div className="rounded-xl border border-sky-500/30 bg-sky-500/10 px-4 py-2 text-xs text-sky-200">
          {status}
        </div>
      )}

      {/* Skills (Teach & Replay) */}
      <section className="space-y-3">
        <div className="flex items-center justify-between">
          <div className="flex items-center gap-2 text-sm font-semibold text-white">
            <BookOpen className="h-4 w-4 text-sky-400" />
            Skills Library (Teach &amp; Replay)
          </div>
          <button
            type="button"
            onClick={async () => {
              const name = `custom.skill_${Date.now().toString().slice(-4)}`;
              await api.saveRecordedSkill(name, 'Recorded workflow from OpenSkyDive');
              await loadAll();
              setStatus(`Saved recorded skill '${name}'.`);
            }}
            className="inline-flex items-center gap-1.5 rounded-lg border border-sky-500/40 bg-sky-500/15 px-3 py-1.5 text-xs font-medium text-sky-200 hover:bg-sky-500/25"
          >
            <Plus className="h-3.5 w-3.5" /> Save Recorded Actions as Skill
          </button>
        </div>

        <div className="grid grid-cols-1 gap-3 md:grid-cols-2">
          {skills.map((sk) => (
            <div key={sk.id} className="rounded-xl border border-slate-800 bg-slate-900/50 p-4">
              <div className="flex items-start justify-between gap-2">
                <div>
                  <div className="font-mono text-xs font-semibold text-sky-300">{sk.name}</div>
                  <p className="mt-1 text-xs text-slate-400">{sk.description || 'Reusable desktop/project skill'}</p>
                </div>
                <span className="rounded bg-slate-800 px-1.5 py-0.5 text-[10px] text-slate-300">
                  {sk.risk_tier}
                </span>
              </div>
              <div className="mt-3 flex justify-end">
                <button
                  type="button"
                  onClick={() => onRunSkillPrompt(`Run skill ${sk.name}: ${sk.description}`)}
                  className="inline-flex items-center gap-1 rounded-lg bg-sky-500/20 px-2.5 py-1 text-xs font-medium text-sky-200 hover:bg-sky-500/30"
                >
                  <Play className="h-3 w-3" /> Replay Skill
                </button>
              </div>
            </div>
          ))}
        </div>
      </section>

      {/* MCP Host & Token Overhead Meter */}
      <section className="space-y-3">
        <div className="flex items-center justify-between">
          <div className="flex items-center gap-2 text-sm font-semibold text-white">
            <Plug className="h-4 w-4 text-indigo-400" />
            Native MCP Host (stdio &amp; Streamable HTTP)
          </div>
          <span className="rounded-full border border-slate-700 bg-slate-900 px-2.5 py-0.5 text-[11px] text-slate-300">
            Schema Token Overhead: <strong className="text-sky-300">{totalMcpTokens}</strong> tokens
          </span>
        </div>

        <div className="rounded-xl border border-slate-800 bg-slate-900/50 p-4">
          <div className="text-xs text-slate-400">
            Import standard <code className="text-sky-300">mcp.json</code> (compatible with Antigravity, Cursor,
            Claude Desktop, LM Studio):
          </div>
          <textarea
            value={mcpJson}
            onChange={(e) => setMcpJson(e.target.value)}
            rows={5}
            className="mt-2 w-full rounded-lg border border-slate-700 bg-slate-950 p-2.5 font-mono text-xs text-slate-200"
          />
          <button
            type="button"
            onClick={async () => {
              try {
                const list = await api.importMcpJson(mcpJson);
                setServers(list);
                setStatus('Imported MCP server configuration.');
              } catch (e: any) {
                setStatus(String(e));
              }
            }}
            className="mt-2 rounded-lg bg-indigo-500/20 px-3 py-1.5 text-xs font-semibold text-indigo-200 hover:bg-indigo-500/30"
          >
            Import mcp.json
          </button>
        </div>

        <div className="space-y-2">
          {servers.map((srv) => (
            <div
              key={srv.id}
              className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-slate-800 bg-slate-900/60 p-3.5"
            >
              <div>
                <div className="flex items-center gap-2 text-sm font-medium text-white">
                  <span className={`h-2 w-2 rounded-full ${srv.connected ? 'bg-emerald-400' : 'bg-slate-600'}`} />
                  {srv.name}
                  <span className="rounded bg-slate-800 px-1.5 py-0.5 font-mono text-[10px] text-slate-400">
                    {srv.transport}
                  </span>
                </div>
                <div className="mt-0.5 text-[11px] text-slate-400">
                  {srv.tools.length} tools · ~{srv.estimated_tokens} tokens
                </div>
              </div>
              <div className="flex items-center gap-2">
                <button
                  type="button"
                  onClick={async () => {
                    try {
                      await api.connectMcpServer(srv.id);
                      await loadAll();
                      setStatus(`Connected to MCP server '${srv.name}'.`);
                    } catch (e: any) {
                      setStatus(`MCP probe failed: ${String(e)}`);
                    }
                  }}
                  className="inline-flex items-center gap-1 rounded-lg border border-slate-700 bg-slate-800 px-2.5 py-1 text-xs text-slate-200 hover:bg-slate-700"
                >
                  <RefreshCw className="h-3 w-3" /> Probe Tools
                </button>
                <button
                  type="button"
                  onClick={async () => {
                    await api.deleteMcpServer(srv.id);
                    await loadAll();
                  }}
                  className="rounded-lg p-1.5 text-slate-400 hover:bg-rose-500/20 hover:text-rose-300"
                >
                  <Trash2 className="h-3.5 w-3.5" />
                </button>
              </div>
            </div>
          ))}
        </div>
      </section>

      {/* Inspectable User Memory */}
      <section className="space-y-3">
        <div className="flex items-center gap-2 text-sm font-semibold text-white">
          <Brain className="h-4 w-4 text-emerald-400" />
          Inspectable Memory Preferences
        </div>
        <div className="flex gap-2">
          <input
            value={memKey}
            onChange={(e) => setMemKey(e.target.value)}
            placeholder="Key (e.g. figma_export_scale)"
            className="w-48 rounded-lg border border-slate-700 bg-slate-950 px-3 py-1.5 text-xs text-white"
          />
          <input
            value={memVal}
            onChange={(e) => setMemVal(e.target.value)}
            placeholder="Preference value (e.g. Always export PNG at 2x)"
            className="flex-1 rounded-lg border border-slate-700 bg-slate-950 px-3 py-1.5 text-xs text-white"
          />
          <button
            type="button"
            onClick={async () => {
              if (!memKey.trim() || !memVal.trim()) return;
              await api.addMemory('global', memKey.trim(), memVal.trim());
              setMemKey('');
              setMemVal('');
              await loadAll();
            }}
            className="rounded-lg bg-emerald-500/20 px-3 py-1.5 text-xs font-semibold text-emerald-200 hover:bg-emerald-500/30"
          >
            Save
          </button>
        </div>
        <div className="space-y-1.5">
          {memories.map((m) => (
            <div key={m.id} className="flex justify-between rounded-lg border border-slate-800 bg-slate-900/40 px-3 py-2 text-xs">
              <span className="font-mono text-emerald-300">{m.key}</span>
              <span className="text-slate-300">{m.value}</span>
            </div>
          ))}
        </div>
      </section>
    </div>
  );
};
