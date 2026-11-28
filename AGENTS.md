# AGENTS.md — reglas para el agente en este proyecto

Este proyecto se construye con **kit_craft_anything**. Leé esto antes de tocar código.

## Dónde está el kit

La ruta absoluta al kit quedó escrita en `.kit` (lo crea `bin/project new`). Para usar
sus motores:

```bash
KIT="$(cat .kit)"
source "$KIT/bin/activate"
"$KIT/bin/check"
```

No instales nada globalmente: usá `"$KIT/bin/rea"`, `"$KIT/bin/ghidra"`,
`"$KIT/bin/rust-anything"`, `"$KIT/bin/python3"` y `"$KIT/bin/node"`.

**Todo el trabajo del proyecto vive en esta carpeta.** No escribas en el resto del kit.

## Orden

1. Leé `replica/PLAN.md` (ya aprobado) y `replica/ANALISIS.md`.
2. Si falta el PLAN, no construyas: analizá y escribí el PLAN; esperá el OK.
3. Construí el recorrido principal de punta a punta primero.
4. Verificá en local antes de publicar.
5. La publicación en VPS es opcional. No la inicies sin pedido explícito.

## Reglas

- Marca propia: nombre, colores, textos e iconos nuevos. Nada del original visible.
- Si el original es open source, respetá su licencia y conservá sus avisos.
- Si es cerrado, no copies código, assets ni textos: reconstruí desde la comprensión.
- Nada de secretos en el repositorio. `.gitignore` para `secret/`, `*_vps`, `.env`.
- Probá el recorrido principal en local; no declares éxito sin verlo funcionar.
- Documentá lo que no se sabe como incógnita, no como hecho.

## Comandos

```bash
python3 replica/scripts/parity.py replica/funciones.csv --markdown
python3 replica/scripts/imgdiff.py original.png tuversion.png --out diff.png
python3 replica/scripts/sweep.py . --avoid "<original>" --domains "<dominio>"
```

## Registro del pipeline

`replica/PIPELINE.md` documenta las fases 0–7. Al cerrar una fase, actualizalo con
estado, fecha y evidencia. Antes de cerrar:

```bash
"$(cat .kit)/bin/pipeline" check .
```

## Entrega

Al terminar cada etapa, actualizá `replica/PIPELINE.md`, `replica/PLAN.md` y
`replica/verificacion.md` con lo hecho y lo que falta. El siguiente agente tiene que
poder seguir sin adivinar.
