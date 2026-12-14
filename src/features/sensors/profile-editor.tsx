import { useMemo, useState } from "react";

import { useEscapeClose } from "@shared/lib/escape-stack";
import type { HwNode, HwSensor } from "@shared/model/types";
import {
  createSeedBlocksFromSimple,
  formatSensorValue,
  hardwareDisplayName,
  type CustomProfileBlock,
  type CustomSensorProfile,
} from "./model";

export function ProfileEditorModal({
  initial,
  allHardware,
  onSave,
  onDelete,
  onClose,
}: {
  initial: CustomSensorProfile | null;
  allHardware: HwNode[];
  onSave: (profile: CustomSensorProfile) => void;
  onDelete?: () => void;
  onClose: () => void;
}) {
  const [name, setName] = useState(() => initial?.name ?? "Мой профиль");
  const [blocks, setBlocks] = useState<CustomProfileBlock[]>(() =>
    initial
      ? initial.blocks.map((b) => ({ ...b, items: b.items.map((i) => ({ ...i })) }))
      : createSeedBlocksFromSimple(allHardware),
  );
  const [pickingBlockId, setPickingBlockId] = useState<string | null>(null);
  const [sensorSearch, setSensorSearch] = useState("");

  useEscapeClose(true, () => {
    if (pickingBlockId !== null) {
      setPickingBlockId(null);
      return;
    }
    onClose();
  });

  const sensorById = useMemo(() => {
    const map = new Map<string, HwSensor>();
    for (const hw of allHardware) {
      for (const s of hw.sensors) {
        map.set(s.id.toLowerCase(), s);
      }
    }
    return map;
  }, [allHardware]);

  const pickerNodes = useMemo(() => {
    const q = sensorSearch.trim().toLowerCase();
    return allHardware
      .map((hw) => {
        const hwLabel = hardwareDisplayName(hw, allHardware);
        const sensors = hw.sensors.filter((s) => {
          if (!q) return true;
          return (
            s.name.toLowerCase().includes(q) ||
            s.id.toLowerCase().includes(q) ||
            hwLabel.toLowerCase().includes(q)
          );
        });
        return { hw, hwLabel, sensors };
      })
      .filter((entry) => entry.sensors.length > 0);
  }, [allHardware, sensorSearch]);

  const addBlock = () => {
    const idx = blocks.length + 1;
    setBlocks((prev) => [
      ...prev,
      {
        id: `blk-${Date.now().toString(36)}-${idx}`,
        title: `Блок ${idx}`,
        items: [],
      },
    ]);
  };

  const moveBlock = (idx: number, dir: -1 | 1) => {
    const nextIdx = idx + dir;
    if (nextIdx < 0 || nextIdx >= blocks.length) return;
    setBlocks((prev) => {
      const copy = [...prev];
      const [item] = copy.splice(idx, 1);
      copy.splice(nextIdx, 0, item);
      return copy;
    });
  };

  const removeBlock = (blockId: string) => {
    setBlocks((prev) => prev.filter((b) => b.id !== blockId));
    if (pickingBlockId === blockId) setPickingBlockId(null);
  };

  const updateBlock = (blockId: string, updater: (b: CustomProfileBlock) => CustomProfileBlock) => {
    setBlocks((prev) => prev.map((b) => (b.id === blockId ? updater(b) : b)));
  };

  const addSensorToBlock = (blockId: string, sensor: HwSensor) => {
    updateBlock(blockId, (b) => {
      if (b.items.some((i) => i.sensorId.toLowerCase() === sensor.id.toLowerCase())) {
        return b;
      }
      return {
        ...b,
        items: [...b.items, { sensorId: sensor.id }],
      };
    });
  };

  const handleSave = () => {
    const cleanName = name.trim() || "Мой профиль";
    onSave({
      id: initial?.id ?? `prof-${Date.now().toString(36)}`,
      name: cleanName,
      blocks,
    });
  };

  return (
    <div className="fixed inset-0 z-40 flex items-center justify-center p-3" role="presentation">
      <button
        type="button"
        className="modal-backdrop-enter absolute inset-0 border-0 bg-void/75 backdrop-blur-[2px]"
        aria-label="Закрыть конструктор"
        onClick={onClose}
      />
      <div
        className="modal-enter relative z-[1] flex max-h-[88vh] w-full max-w-[440px] flex-col overflow-hidden rounded-2xl border-2 border-line bg-panel shadow-[0_18px_48px_rgba(0,0,0,0.5)]"
        role="dialog"
        aria-modal="true"
        aria-label="Конструктор профиля датчиков"
      >
        <div className="flex items-center justify-between gap-2 border-b border-line px-3.5 py-2.5">
          <span className="text-[13px] font-medium text-ink">
            {initial ? "Редактирование профиля" : "Новый профиль датчиков"}
          </span>
          <button
            type="button"
            onClick={onClose}
            aria-label="Закрыть"
            className="inline-flex size-7 items-center justify-center rounded-lg border-0 bg-transparent text-muted hover:bg-[var(--color-hover)] hover:text-ink"
          >
            ×
          </button>
        </div>

        <div className="flex flex-col gap-3 overflow-auto p-3.5">
          <div className="flex items-end gap-2">
            <label className="min-w-0 flex-1">
              <span className="mb-1 block text-[11px] text-faint">Название профиля</span>
              <input
                value={name}
                onChange={(e) => setName(e.target.value)}
                placeholder="Например: Игры или Тишина"
                className="w-full rounded-[9px] border border-line bg-surface px-2.5 py-1.5 text-[12.5px] text-ink outline-none focus:border-[color-mix(in_srgb,var(--color-signal)_40%,var(--color-line))]"
              />
            </label>
            <button
              type="button"
              onClick={() => setBlocks(createSeedBlocksFromSimple(allHardware))}
              className="shrink-0 rounded-[9px] border border-line bg-surface px-2.5 py-1.5 text-[11px] text-muted hover:text-ink"
              title="Сбросить блоки на стандартный шаблон «Простой»"
            >
              Из «Простой»
            </button>
          </div>

          <div className="flex items-center justify-between">
            <span className="text-[11.5px] font-medium text-muted">
              Блоки ({blocks.length})
            </span>
            <button
              type="button"
              onClick={addBlock}
              className="rounded-lg border border-line bg-surface px-2.5 py-1 text-[11px] text-ink hover:bg-[var(--color-hover)]"
            >
              + Блок
            </button>
          </div>

          {blocks.length === 0 ? (
            <p className="rounded-xl border border-line bg-surface p-3 text-[12px] text-faint">
              Добавьте хотя бы один блок и выберите в него нужные датчики.
            </p>
          ) : (
            <div className="flex flex-col gap-2.5">
              {blocks.map((block, bIdx) => {
                const isPicking = pickingBlockId === block.id;
                return (
                  <div
                    key={block.id}
                    className="rounded-xl border border-line bg-surface p-2.5"
                  >
                    <div className="flex items-center gap-1.5">
                      <input
                        value={block.title}
                        onChange={(e) =>
                          updateBlock(block.id, (b) => ({ ...b, title: e.target.value }))
                        }
                        aria-label="Название блока"
                        className="min-w-0 flex-1 rounded-lg border border-line bg-panel px-2 py-1 text-[12px] font-medium text-ink outline-none"
                      />
                      <button
                        type="button"
                        disabled={bIdx === 0}
                        onClick={() => moveBlock(bIdx, -1)}
                        className="rounded border border-line bg-panel px-1.5 py-0.5 text-[10.5px] text-muted hover:text-ink disabled:opacity-30"
                        title="Выше"
                      >
                        ↑
                      </button>
                      <button
                        type="button"
                        disabled={bIdx === blocks.length - 1}
                        onClick={() => moveBlock(bIdx, 1)}
                        className="rounded border border-line bg-panel px-1.5 py-0.5 text-[10.5px] text-muted hover:text-ink disabled:opacity-30"
                        title="Ниже"
                      >
                        ↓
                      </button>
                      <button
                        type="button"
                        onClick={() => removeBlock(block.id)}
                        className="rounded border border-line bg-panel px-1.5 py-0.5 text-[10.5px] text-warn-soft hover:bg-[var(--color-hover)]"
                        title="Удалить блок"
                      >
                        ×
                      </button>
                    </div>

                    {block.items.length > 0 ? (
                      <div className="mt-2 flex flex-col gap-1">
                        {block.items.map((item, iIdx) => {
                          const s = sensorById.get(item.sensorId.toLowerCase());
                          return (
                            <div
                              key={item.sensorId}
                              className="flex items-center gap-1.5 rounded-lg border border-line/60 bg-panel px-2 py-1"
                            >
                              <input
                                value={item.alias ?? ""}
                                placeholder={s?.name ?? item.sensorId}
                                onChange={(e) =>
                                  updateBlock(block.id, (b) => ({
                                    ...b,
                                    items: b.items.map((it, idx) =>
                                      idx === iIdx ? { ...it, alias: e.target.value } : it,
                                    ),
                                  }))
                                }
                                title={
                                  s
                                    ? `${s.hardwareName} · ${s.name} (${s.id})`
                                    : item.sensorId
                                }
                                className="min-w-0 flex-1 bg-transparent text-[11.5px] text-ink outline-none placeholder:text-muted"
                              />
                              <span className="shrink-0 font-mono text-[10.5px] text-faint tabular-nums">
                                {s ? formatSensorValue(s.value, s.sensorType, s.unit) : "—"}
                              </span>
                              <button
                                type="button"
                                disabled={iIdx === 0}
                                onClick={() =>
                                  updateBlock(block.id, (b) => {
                                    const arr = [...b.items];
                                    const [moved] = arr.splice(iIdx, 1);
                                    arr.splice(iIdx - 1, 0, moved);
                                    return { ...b, items: arr };
                                  })
                                }
                                className="px-1 text-[10px] text-muted hover:text-ink disabled:opacity-30"
                              >
                                ↑
                              </button>
                              <button
                                type="button"
                                onClick={() =>
                                  updateBlock(block.id, (b) => ({
                                    ...b,
                                    items: b.items.filter((_, idx) => idx !== iIdx),
                                  }))
                                }
                                className="px-1 text-[11px] text-faint hover:text-warn-soft"
                              >
                                ×
                              </button>
                            </div>
                          );
                        })}
                      </div>
                    ) : (
                      <p className="mt-2 text-[11px] text-faint">В блоке пока нет датчиков.</p>
                    )}

                    <div className="mt-2">
                      <button
                        type="button"
                        onClick={() => {
                          setPickingBlockId(isPicking ? null : block.id);
                          setSensorSearch("");
                        }}
                        className="rounded-lg border border-line bg-panel px-2.5 py-1 text-[11px] text-mid hover:bg-[var(--color-hover)]"
                      >
                        {isPicking ? "Скрыть список датчиков" : "+ Добавить датчик"}
                      </button>
                    </div>

                    {isPicking ? (
                      <div className="mt-2 flex flex-col gap-1.5 rounded-lg border border-line bg-panel p-2">
                        <input
                          type="search"
                          value={sensorSearch}
                          onChange={(e) => setSensorSearch(e.target.value)}
                          placeholder="Поиск датчика для добавления..."
                          className="w-full rounded-md border border-line bg-surface px-2 py-1 text-[11.5px] text-ink outline-none placeholder:text-faint"
                        />
                        <div className="max-h-44 overflow-auto pr-0.5">
                          {pickerNodes.map(({ hw, hwLabel, sensors }) => (
                            <div key={hw.id} className="mb-1.5">
                              <div className="sticky top-0 bg-panel py-0.5 text-[10px] font-medium text-faint">
                                {hwLabel}
                              </div>
                              <div className="flex flex-col gap-0.5">
                                {sensors.map((s) => {
                                  const already = block.items.some(
                                    (i) => i.sensorId.toLowerCase() === s.id.toLowerCase(),
                                  );
                                  return (
                                    <button
                                      key={s.id}
                                      type="button"
                                      disabled={already}
                                      onClick={() => addSensorToBlock(block.id, s)}
                                      className="flex items-center justify-between gap-2 rounded px-1.5 py-1 text-left text-[11px] text-muted hover:bg-[var(--color-hover)] hover:text-ink disabled:opacity-40"
                                    >
                                      <span className="min-w-0 truncate">
                                        {s.name}{" "}
                                        <span className="text-[9.5px] text-faint">
                                          ({s.sensorType})
                                        </span>
                                      </span>
                                      <span className="shrink-0 font-mono text-[10.5px] text-faint tabular-nums">
                                        {already
                                          ? "добавлен"
                                          : formatSensorValue(s.value, s.sensorType, s.unit)}
                                      </span>
                                    </button>
                                  );
                                })}
                              </div>
                            </div>
                          ))}
                        </div>
                      </div>
                    ) : null}
                  </div>
                );
              })}
            </div>
          )}
        </div>

        <div className="flex items-center justify-between gap-2 border-t border-line px-3.5 py-2.5">
          {onDelete ? (
            <button
              type="button"
              onClick={onDelete}
              className="rounded-lg border border-line bg-surface px-3 py-1.5 text-[11.5px] text-warn-soft hover:bg-[var(--color-hover)]"
            >
              Удалить профиль
            </button>
          ) : (
            <span />
          )}
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={onClose}
              className="rounded-lg border border-line bg-surface px-3 py-1.5 text-[11.5px] text-muted hover:text-ink"
            >
              Отмена
            </button>
            <button
              type="button"
              onClick={handleSave}
              className="rounded-lg border border-[color-mix(in_srgb,var(--color-signal)_45%,var(--color-line))] bg-raised px-3.5 py-1.5 text-[11.5px] font-medium text-ink hover:bg-[var(--color-hover-strong)]"
            >
              Сохранить
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
