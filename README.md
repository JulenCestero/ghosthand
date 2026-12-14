# Simulador de actividad

Aplicación de escritorio para Windows que simula actividad de ratón y teclado dentro de un área de la pantalla. Sirve para probar sistemas que distinguen actividad humana legítima.

## Qué hace

- Mueve el ratón con trayectorias curvas, con aceleración y frenado, solo dentro del área definida. El área puede ser un rectángulo o un polígono cualquiera, también cóncavo.
- Hace un clic al terminar cada movimiento. Nunca hay un clic mientras el ratón se mueve: el clic llega tras una pausa de asentamiento y solo si el cursor está quieto en su destino.
- Teclado opcional:
  - Teclas sueltas: pulsa al azar una de las teclas de la lista.
  - Texto: escribe una línea cada cierto tiempo con un ritmo humano (pausas variables y alguna errata corregida). Al acabar el texto vuelve a la primera línea.
- Botón Start/Stop y una hotkey global configurable (F6 por defecto) que funciona aunque la ventana esté minimizada.
- Tema oscuro (por defecto) o claro, con un selector en la cabecera.
- Guarda la configuración al cerrar.

## Uso

1. Compila y arranca:

   ```powershell
   cargo run --release
   ```

2. Define el área:
   - Rectángulo (2 clics): haz clic en dos esquinas opuestas.
   - Polígono nuevo: haz clic en cada vértice y pulsa Enter.
   - Añadir puntos: añade vértices al polígono actual.

   En la pantalla de selección, el clic derecho o Retroceso deshace el último punto y Esc cancela.
3. Ajusta el intervalo entre clics y su delta. Cada espera es un valor al azar entre `intervalo - delta` e `intervalo + delta`.
4. Elige el modo de teclado. Las teclas y el texto van a la ventana que tenga el foco, que suele ser la que recibió el último clic.
5. Opcional: en Duración, elige cuánto dura (horas y minutos) o hasta qué hora. Una hora que ya pasó hoy cuenta como la de mañana.
6. Pulsa Start o la hotkey. Pulsa otra vez para parar.

## Limitaciones

- El área se define en el monitor principal.
- Mientras la simulación corre, la configuración no se puede editar.

## Desarrollo

```powershell
cargo test      # geometría: puntos y trayectorias dentro del polígono
cargo clippy
```

Usa eframe (renderer glow), enigo, global-hotkey y xcap.

Para regenerar el icono:

```powershell
uv run tools/make_icon.py assets
```

Para probar sin tocar tu configuración, apunta `SIMULADOR_CONFIG_FILE` a otro fichero `.ron`.

Para ver la interfaz sin pantalla (por ejemplo, con la sesión bloqueada), `SIMULADOR_SNAPSHOT` guarda una captura que renderiza la propia app y sale:

```powershell
$env:SIMULADOR_SNAPSHOT = "captura.bmp;open=teclado"   # open=area|clics|teclado|duracion|hotkey; ;start (solo con cargo run, sin --release) para el estado en marcha
cargo run --release
```
