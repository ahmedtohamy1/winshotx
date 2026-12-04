/**
 * Los tipos que comparten las piezas nuevas, espejo de `src-tauri/src/contrato.rs`: si cambia
 * uno, cambia el otro en el mismo commit.
 *
 * Todo viene vacio o apagado de serie, y una peticion sin estos campos exporta igual que
 * antes.
 */

/** Cuánto se suaviza el puntero dibujado. */
export type Suavizado = "nada" | "poco" | "mucho";

/** El sonido de cada clic: uno de los tres de serie, o uno propio ya copiado a la app. */
export type ClicElegido =
  | { tipo: "suave" }
  | { tipo: "grave" }
  | { tipo: "toque" }
  | { tipo: "propio"; ruta: string };

/** Una pista en el editor: qué archivo es, encendida o no, y a qué volumen. */
export interface PistaDeSonido {
  /** Ruta absoluta del WAV que dejó la grabación. */
  ruta: string;
  /** Lo más alto que sonó, de 0 a 1. Sin dato (sesiones de antes), `null` y no avisa. */
  pico: number | null;
  /** Cuántos dB se subió al grabar porque llegó casi muda. Sin subir, `null`. */
  subida: number | null;
}

/** Un rato en el que se escribió. Solo cuándo, nunca qué teclas. */
export interface TramoEscritura {
  desdeMs: number;
  hastaMs: number;
}

/** Por debajo de este pico (-40 dBFS) una pista no se oye. Es el `PICO_CASI_MUDO` de Rust. */
export const CASI_MUDA = 328 / 32_767;

/** Los tres clics de serie, en el orden en que se ofrecen. */
export const CLICS_DE_SERIE: { valor: ClicElegido; nombre: string }[] = [
  { valor: { tipo: "suave" }, nombre: "Suave" },
  { valor: { tipo: "grave" }, nombre: "Grave" },
  { valor: { tipo: "toque" }, nombre: "Toque" },
];

/** Si dos opciones de sonido son la misma, para marcar cuál está elegida. */
export function mismoClic(a: ClicElegido | null, b: ClicElegido | null): boolean {
  if (!a || !b) return !a && !b;
  if (a.tipo !== b.tipo) return false;
  return a.tipo !== "propio" || (b.tipo === "propio" && a.ruta === b.ruta);
}
