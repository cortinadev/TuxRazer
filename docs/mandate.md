# TuxRazer — contexto y mandato del equipo

> Documento fundacional del proyecto (mandato original del propietario, en español). Las decisiones derivadas se registran en `docs/research.md`, `docs/architecture.md` y `docs/roadmap.md`.

## Objetivo
Crear una aplicación de escritorio Linux de código abierto para configurar periféricos Razer, inspirada en MacRazer. Debe ser una alternativa moderna a Synapse, no un simple panel RGB. Nombre definitivo: TuxRazer. Proyecto independiente, no afiliado a Razer.

## Investigación obligatoria antes de implementar
- MacRazer: localizar el upstream exacto, revisar arquitectura, UX, funcionalidades, protocolos, licencia y recursos reutilizables.
- openrazer/openrazer — drivers, daemon, API D-Bus, capacidades y compatibilidad.
- polychromatic/polychromatic — UX, efectos, diagnóstico y gestión de dispositivos.
- z3ntu/RazerGenie — integración D-Bus desde cliente no Python.
- 1kc/razer-macos — protocolos alternativos.
- CalcProgrammer1/OpenRGB — protocolos y RGB.
- sezanzeb/input-remapper — remapeo y macros.
- tauri-apps/tauri y dbus2/zbus — stack propuesto.

Registrar URLs, commits, licencias, hallazgos y decisiones en `docs/research.md`. No copiar código ni assets sin verificar obligaciones de licencia y atribución.

## Arquitectura propuesta (validar, no imponer)
Tauri 2 + React + TypeScript + Rust; backend OpenRazer mediante D-Bus (zbus), con interfaz de proveedor desacoplada y mock para pruebas. No escribir drivers propios para el MVP. HID directo como posible backend posterior, sin competir por el dispositivo con OpenRazer. No ejecutar la GUI como root. Validar entradas IPC, rangos DPI y capacidades reales; no inventar soporte de dispositivos. Persistencia local de perfiles versionada. UI responsive, oscura, accesible, con estados de carga, desconexión y error; diseño propio, sin copiar logos propietarios.

## Alcance MVP
1. Detectar dispositivos y sus capacidades; hotplug y reconexión.
2. DPI, polling rate, RGB (efectos soportados), batería y ajustes disponibles según modelo.
3. Perfiles locales y aplicación explícita de configuración; evitar escrituras innecesarias al hardware.
4. Diagnóstico de OpenRazer: daemon, D-Bus, permisos, módulos/DKMS, USB y compatibilidad; instrucciones de reparación no destructivas y específicas por distro.
5. Bandeja de sistema cuando el escritorio la soporte. Documentación de instalación y dependencias.

Priorizar CachyOS/Arch como entorno inicial, luego Ubuntu/Fedora. Considerar Wayland y X11. Remapeo, macros, efectos avanzados, backend HID y sincronización quedan fuera del MVP salvo decisión documentada.

## Entregables y aceptación
- README en inglés, instrucciones reproducibles, screenshots reales cuando existan, limitaciones y matriz de compatibilidad sin afirmaciones no verificadas.
- CI con lint, typecheck, tests frontend/backend y build Linux; documentar dependencias del sistema.
- Demo funcional con mock y pruebas de integración D-Bus cuando haya entorno disponible. Separar pruebas simuladas de validación física; nunca afirmar que hardware no probado funciona.
- Manejo de daemon ausente, permisos insuficientes, dispositivos no compatibles y desconexiones sin crash.
- Sin telemetría por defecto, sin secretos, sin operaciones privilegiadas automáticas. Revisar licencias y seguridad antes de release.

## Orden de ejecución
1. Inicializar/verificar repo público y leer referencias.
2. Presentar decisiones técnicas y riesgos; resolver bloqueos reales con el propietario.
3. Definir contrato backend/frontend, scaffolding y CI.
4. Implementar vertical slice: enumerar un dispositivo, mostrar capacidades, leer y modificar un ajuste soportado.
5. Ampliar MVP, probar, documentar y preparar release candidata. No publicar release estable sin validación suficiente.
