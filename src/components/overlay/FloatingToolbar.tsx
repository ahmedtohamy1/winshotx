import { ArrowUpRight, Check, Circle, Copy, Download, Pencil, Pin, QrCode, Square, Type, Undo2, X } from "lucide-react";
import type { CaptureMode } from "../../lib/types";
import { GlassPanel } from "../ui/GlassPanel";
import { IconButton } from "../ui/IconButton";
import { useT } from "../../lib/i18n";
import { COLORES } from "../../lib/anotaciones";

interface Props {
  left: number;
  top: number;
  /** La barra se pega arriba de la seleccion cuando abajo no cabe. */
  flipped: boolean;
  busy: boolean;
  /** Lo que se eligio arriba: manda en lo que puede hacerse con esta seleccion. */
  modo: CaptureMode;
  onCopy: () => void;
  onSave: () => void;
  onEdit: () => void;
  /** Deja la captura flotando encima de todo, en su sitio, hasta que se cierre. */
  onPin: () => void;
  /** Lee el texto de la captura y lo copia, sin la imagen. */
  onText: () => void;
  /** Lee los códigos QR de la captura y copia lo que dicen, uno por línea. */
  onQr: () => void;
  onRecord: () => void;
  onCancel: () => void;
  herramienta?: "arrow" | "box" | null;
  onArrow?: () => void;
  onBox?: () => void;
  color?: string;
  onColor?: (c: string) => void;
  marcasCount?: number;
  onUndo?: () => void;
}

/**
 * Qué hacer con la foto ya recortada.
 *
 * Grabar en GIF o en vídeo ya no está aquí: eso se elige arriba, antes de recortar, en la
 * misma barra que en el perfil "se copia sola". Tenerlo en los dos sitios significaba que
 * el icono de GIF eran unas chispas, que no dicen nada, al lado del de vídeo.
 */
export function FloatingToolbar({
  left,
  top,
  flipped,
  busy,
  modo,
  onCopy,
  onSave,
  onEdit,
  onPin,
  onText,
  onQr,
  onRecord,
  onCancel,
  herramienta = null,
  onArrow,
  onBox,
  color = COLORES[0],
  onColor,
  marcasCount = 0,
  onUndo,
}: Props) {
  const t = useT();
  return (
    <div
      style={{ left, top }}
      className={`absolute z-40 -translate-x-1/2 ${flipped ? "-translate-y-full" : ""}`}
      onPointerDown={(e) => e.stopPropagation()}
    >
      <GlassPanel className="flex items-center gap-0.5 rounded-xl p-1">
        {modo === "still" ? (
          <>
            <IconButton
              icon={Copy}
              label={t("Copiar")}
              shortcut="Ctrl+C"
              onClick={onCopy}
              disabled={busy}
            />
            <IconButton
              icon={Download}
              label={t("Guardar")}
              shortcut="Ctrl+S"
              onClick={onSave}
              disabled={busy}
            />
            <span className="mx-0.5 h-5 w-px bg-white/10" />
            <IconButton
              icon={ArrowUpRight}
              label={t("Flecha")}
              onClick={onArrow}
              disabled={busy}
              active={herramienta === "arrow"}
            />
            <IconButton
              icon={Square}
              label={t("Rectángulo")}
              onClick={onBox}
              disabled={busy}
              active={herramienta === "box"}
            />
            {marcasCount > 0 && onUndo && (
              <IconButton
                icon={Undo2}
                label={t("Deshacer")}
                shortcut="Ctrl+Z"
                onClick={onUndo}
                disabled={busy}
              />
            )}
            {/* Color dots - only show when annotation active or has marks */}
            {(herramienta || marcasCount > 0) && onColor && (
              <>
                <span className="mx-0.5 h-5 w-px bg-white/10" />
                <div className="flex items-center gap-1 px-1">
                  {COLORES.slice(0, 4).map((c) => (
                    <button
                      key={c}
                      type="button"
                      onClick={() => onColor(c)}
                      title={c}
                      aria-label={c}
                      aria-pressed={color === c}
                      style={{ background: c }}
                      className={`size-[18px] rounded-full border-2 transition-all ${color === c ? "border-white scale-110 shadow-sm" : "border-white/20 hover:border-white/50"}`}
                    />
                  ))}
                </div>
              </>
            )}
            <span className="mx-0.5 h-5 w-px bg-white/10" />
            <IconButton
              icon={Pencil}
              label={t("Editar")}
              shortcut="E"
              onClick={onEdit}
              disabled={busy}
            />
            <IconButton
              icon={Pin}
              label={t("Anclar")}
              shortcut="A"
              onClick={onPin}
              disabled={busy}
            />
            <IconButton
              icon={Type}
              label={t("Copiar el texto")}
              shortcut="T"
              onClick={onText}
              disabled={busy}
            />
            <IconButton
              icon={QrCode}
              label={t("Leer el código QR")}
              shortcut="Q"
              onClick={onQr}
              disabled={busy}
            />
          </>
        ) : (
          // Un botón, y grande: aquí ya está elegido si es vídeo o GIF. Lo que falta es
          // dejar ajustar el recuadro antes de empezar, que grabando importa más que en
          // una foto porque lo que salga mal se descubre minutos después.
          <button
            type="button"
            onClick={onRecord}
            disabled={busy}
            className="flex h-8 items-center gap-2 rounded-lg bg-red-500 px-3.5 text-[13px] font-semibold text-white transition-colors hover:bg-red-400 disabled:opacity-50"
          >
            <Circle className="size-3 fill-current" />
            {modo === "gif" ? t("Grabar GIF") : t("Grabar vídeo")}
          </button>
        )}
        <span className="mx-0.5 h-5 w-px bg-white/10" />
        <IconButton icon={X} label={t("Cancelar")} shortcut="Esc" onClick={onCancel} danger />
      </GlassPanel>
      {busy && (
        <div className="mt-1.5 flex items-center gap-1.5 rounded-lg bg-neutral-900/90 px-2 py-1 text-[11px] text-neutral-300 shadow-lg">
          <Check className="size-3 text-emerald-400" /> {t("Procesando…")}
        </div>
      )}
    </div>
  );
}

