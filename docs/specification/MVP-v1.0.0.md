# idvc-man — MVP v1.0.0 Canonical Specification

**Estado:** consolidado (canonical)  
**Versión del producto:** MVP v1.0.0  
**Plataforma:** Linux  
**Stack:** Rust 1.100.1+ · GPUI Kit · Hexagonal / Ports and Adapters  
**Método:** TDD (RED → GREEN → REFACTOR), gates ODD  
**Principio rector:** protección de los datos del usuario por encima de la disponibilidad de una operación.

Este documento consolida los requisitos de producto y técnicos de los informes de investigación originales:

- `docs/specification/source/iphone-manager-mvp-v1-report.md` (v1)
- `docs/specification/source/iphone-manager-mvp-v1-report-v2.md` (v2)

Los documentos fuente se preservan **sin modificar** bajo `docs/specification/source/`. Donde v1 y v2 difieren, se aplica la regla de consolidación: se preservan todos los requisitos no conflictivos; las decisiones explícita y corregidas en v2 tienen prioridad; los conflictos irresolubles se registran como decisiones abiertas con propuesta de ADR.

---

## 1. Alcance del producto (product scope)

`idvc-man` es una aplicación de escritorio nativa para Linux que gestiona iPhones. Su objetivo es permitir al usuario:

1. Detectar conexión/desconexión USB de iPhone.
2. Identificar el dispositivo y leer su información.
3. Crear, listar, validar, importar y restaurar backups locales.
4. Consultar el catálogo de firmwares (IPSW) de `ipsw.me`.
5. Descargar, verificar (SHA-256) e inspeccionar IPSW.
6. Ejecutar actualizaciones iOS no-destructivas (modo estricto no-erase) con controles de seguridad explícitos.
7. Recuperar de fallos de actualización con autorización explícita del usuario.

La aplicación nunca ejecuta operaciones de red, borrado o restauración automática sin consentimiento previo, explícito y por operación.

---

## 2. Requerimientos funcionales

### 2.1 Incluidos en el MVP v1.0.0

| ID | Requisito |
|----|-----------|
| FR-01 | Detección de conexión y desconexión USB de iPhone. |
| FR-02 | Detección de estados: normal, bloqueado/no emparejado, recuperación/DFU (cuando las herramientas instaladas lo permitan). |
| FR-03 | Lectura de `ProductType`, versión iOS, build y demás propiedades necesarias para identificar el dispositivo. `ProductType` (ej. `iPhone15,2`) es la clave para consultar el catálogo IPSW. |
| FR-04 | Emparejamiento/trust asistido por el usuario desde el iPhone. La app no solicita ni almacena el código de desbloqueo del dispositivo. |
| FR-05 | Creación de backups locales, inventario de backups propios e importación de carpetas de backup compatibles creadas externamente. |
| FR-06 | Validación estructural e integridad local de los backups antes de presentarlos como restaurables. |
| FR-07 | Restauración desde un backup propio o externo compatible, con confirmación explícita del dispositivo destino y de la operación. |
| FR-08 | Consulta de firmwares del modelo actual desde `ipsw.me` (GET `/v4/device/{ProductType}?type=ipsw`). |
| FR-09 | Selección del último firmware marcado como `signed` o de otra versión firmada de la lista. |
| FR-10 | Descarga de IPSW a archivo temporal `.part`, cálculo de SHA-256, comparación con metadatos de confianza y publicación atómica del archivo verificado. |
| FR-11 | Importación de IPSW descargado manualmente, inspección del contenido y comparación contra el checksum del catálogo cuando exista coincidencia inequívoca. |
| FR-12 | Preflight del IPSW: compatibilidad con producto/board del dispositivo y presencia de la ruta de actualización que preserva datos. |
| FR-13 | Actualización local con IPSW ya verificado, sujeta a autorización de red separada para el servicio TSS de Apple. |
| FR-14 | Registro de operaciones, fases, progreso, resultados, errores y recomendaciones de recuperación. |
| FR-15 | Consentimiento previo y explícito para cada operación que genere tráfico de red. |
| FR-16 | Confirmación explícita para restauraciones, cambios de cifrado del backup y cualquier operación con riesgo de pérdida de datos. |
| FR-17 | Producción de `.deb` para Debian/Ubuntu con dependencias resueltas por APT. |
| FR-18 | Producción de `.AppImage` portable con detección de integración del host y asistencia opcional vía PackageKit/PolicyKit. |

### 2.2 Fuera del MVP (exclusiones)

| ID | Exclusión |
|----|-----------|
| EX-01 | Downgrade a firmware no firmado, SHSH blobs, jailbreak, custom firmware o bypass de Activation Lock. |
| EX-02 | Sincronización de música/fotos/archivos, gestión de aplicaciones, mensajería, shell remoto o exploración completa del filesystem. |
| EX-03 | Backup de iCloud o servicios en la nube. |
| EX-04 | Desencriptado, recuperación o eliminación de contraseñas de backups cuya password se desconozca. |
| EX-05 | Restauración automática del dispositivo después de un fallo de actualización. |
| EX-06 | Promesa de backup completo de todo el estado del iPhone ni compatibilidad universal entre generaciones. |
| EX-07 | Actualizaciones automáticas, comprobaciones de firmware en background, telemetría o petición de red no iniciada por acción explícita del usuario. |
| EX-08 | Soporte Windows/macOS en v1.0.0 (la arquitectura no debe impedir añadirlos después). |
| EX-09 | Paquete nativo Arch (`.pkg.tar.zst`) o RPM como artefactos oficiales de v1.0.0 (fuera de alcance; entregables acordados: `.deb` y `.AppImage`). |

---

## 3. Requerimientos no funcionales

| ID | Requisito |
|----|-----------|
| NF-01 | Lenguaje: Rust, toolchain mínima 1.100.1 (verificar release exacta y disponibilidad). |
| NF-02 | Desktop UI: GPUI Kit. No introducir Tauri, React, Electron ni frameworks de desktop no relacionados. |
| NF-03 | Arquitectura: Hexagonal / Ports and Adapters; regla de dependencia hacia adentro (dominio independiente). |
| NF-04 | Pruebas: TDD obligatorio, RED → GREEN → REFACTOR. |
| NF-05 | La aplicación debe ser testeable sin un iPhone físico (fakes y adapters determinísticos). |
| NF-06 | Nunca prometer rollback exacto garantizado de una actualización iOS. |
| NF-07 | Una actualización no debe silenciosamente transicionar a erase/restore. |
| NF-08 | Si no se puede demostrar un camino no-destructivo seguro, la operación debe rechazarse antes de modificar el dispositivo. |
| NF-09 | Nunca ejecutar automáticamente una operación potencialmente destructiva como compensación por un fallo de actualización. |
| NF-10 | Todo acceso a red requiere autorización de usuario previa y explícita. |
| NF-11 | Toda operación destructiva o potencialmente con pérdida de datos requiere confirmación explícita. |
| NF-12 | `Cargo.lock` debe commitearse (aplicación de desktop). |
| NF-13 | Versiones de dependencias pinadas intencionalmente. |

---

## 4. Invariantes de seguridad y protección de datos

Estas invariantes son no-negociables a nivel de proyecto:

- **SI-01.** Toda acción dependiente de red requiere autorización previa del usuario, especificando la operación y su alcance.
- **SI-02.** Toda acción destructiva o potencialmente con pérdida de datos requiere confirmación explícita; una confirmación de UI no sustituye la validación de seguridad en el backend.
- **SI-03.** Nunca ejecutar strings de shell arbitrarios. Los comandos nativos usan rutas de ejecutable explícitas y listas de argumentos estructuradas (`Command::new` + argumentos separados; nunca `sh -c` ni interpolación de strings).
- **SI-04.** No usar `--erase`, `--remove`, `--system`, `--latest` ni selección implícita de firmware en flujos seguros.
- **SI-05.** No ejecutar `sudo`, `apt`, `pacman`, `dnf` ni scripts privilegiados directamente desde el flujo normal de la aplicación.
- **SI-06.** No iniciar un segundo daemon `usbmuxd` ni modificar reglas udev/systemd desde la app.
- **SI-07.** No pasar passwords por argv ni escribirlos en logs. No persistir passwords en v1.
- **SI-08.** No loguear contenidos de backup, secretos, registros de pairing ni credenciales; sanitizar UDID, serial, nombres de usuario y rutas sensibles.
- **SI-09.** No declarar un backup "completo" solo por exit code 0; requiere verificación de resultado, metadatos estructurales y lectura/listado de validación.
- **SI-10.** No publicar un backup parcial como restaurable; los backups interrumpidos quedan como `.partial` o en cuarentena.
- **SI-11.** No restaurar automáticamente en respuesta a un error; el usuario decide con autorización separada.
- **SI-12.** No sobrescribir datos de usuario existentes sin autorización explícita.
- **SI-13.** No afirmar backup exitoso sin un estado de finalización verificable.
- **SI-14.** No afirmar actualización de firmware segura sin un preflight verificado.
- **SI-15.** Cada caso de uso declara un nivel de riesgo (`ReadOnly`, `Network`, `LocalWrite`, `DeviceMutation`, `PotentialDataLoss`) y la capa de aplicación exige un token de aprobación ligado a la operación, dispositivo, firmware/backup seleccionado y vencimiento.

---

## 5. Arquitectura

### 5.1 Dirección de dependencias (regla hacia adentro)

```text
GPUI Presentación
       |
       v
Application / Casos de uso
       |
       v
Domain

Infrastructure Adapters ---> Domain Ports
       |
       v
Native tools / HTTP / Filesystem / Linux
```

- **Domain:** entidades, value objects, invariantes, estados de operación, errores tipados, políticas de seguridad. No depende de GPUI, libimobiledevice, idevicerestore, HTTP, APIs Linux específicas ni filesystem concreto.
- **Application:** casos de uso, orquestación de operaciones, coordinación de consent, precondiciones de seguridad, definición de puertos, contratos de progreso y cancelación.
- **Adapters:** integración de procesos nativos, clientes HTTP, descubrimiento de dispositivos, operaciones de backup en filesystem, validación de IPSW, integración con el host.
- **GPUI:** presentación, estado de vista, interacción de usuario, confirmación explícita UX, progreso de operación. Nunca lógica de seguridad autoritativa exclusivamente en la UI.

### 5.2 Organización de workspace

```text
crates/
  iphone-domain/          # modelos, invariantes, errores, estados puros
  iphone-application/     # casos de uso, puertos, coordinadores
  iphone-adapters/        # HTTP, fs, udev, CLI nativas, parsers
  iphone-gpui/            # shell desktop y presentación

app/
  desktop/                # composición raíz (binario idvc-man)
```

No crear un crate por cada entidad de dominio. Separar adaptadores en crates independientes solo mediante ADR cuando haya un motivo real.

### 5.3 Casos de uso principales

`WatchForDevices`, `IdentifyDevice`, `PairDevice`, `CreateBackup`, `ListManagedBackups`, `InspectExternalBackup`, `RestoreBackup`, `ListFirmwareForDevice`, `InspectLocalIpsw`, `DownloadAndVerifyIpsw`, `PreflightFirmwareUpdate`, `ExecuteNonErasingUpdate`, `RecoverFailedUpdate`, `GetOperationHistory`.

### 5.4 Puertos

`DeviceDiscoveryPort`, `DeviceInfoPort`, `PairingPort`, `BackupPort`, `BackupInspectionPort`, `BackupCatalogPort`, `FirmwareCatalogPort`, `FirmwareDownloadPort`, `IpswInspectionPort`, `RestorePort`, `ProcessRunnerPort`, `FileSystemPort`, `UsbEventPort`, `NetworkConsentPort`, `DestructiveApprovalPort`, `ClockPort`, `OperationJournalPort`.

Los puertos exponen resultados tipados, progreso y fallos clasificados, nunca `std::process::Output` ni strings parseados dentro del dominio.

### 5.5 Estado y coordinación de operaciones

Máquina de estados explícita:

```text
Created → Preflight → WaitingForConsent → WaitingForConfirmation
       → Running → Verifying → Succeeded
                          └→ Failed / Interrupted / RecoveryRequired
```

Subfases de actualización: `DeviceCheck`, `BackupCheck`, `FirmwareCheck`, `TssAuthorization`, `Prepare`, `Write`, `Reboot`, `Reconnect`, `PostVerify`.

El diario de operaciones persiste antes/después de los pasos importantes. Sólo una operación mutante por dispositivo a la vez. Cancelación permitida en puntos seguros (consultas, descargas, backups); una vez iniciada la escritura de firmware, no matar el proceso por un botón genérico de cancelar.

---

## 6. Elecciones tecnológicas

| Capa | Elección | Justificación |
|------|----------|---------------|
| Lenguaje | Rust 1.100.1+ | Toolchain mínima, estabilidad, seguridad de memoria |
| UI | GPUI Kit 1.1.0 | GUI nativa Rust, tests headless de UI, Linux soportado |
| Serialización | serde + serde_json | JSON del catálogo IPSW y manifiestos propios |
| Hashes | sha2 | SHA-256 de IPSW y ficheros de backup |
| UUID | uuid (v4, serde) | Identificador aleatorio por backup |
| Tiempo | time (serde) | Timestamp UTC estable |
| Errores | thiserror | Errores tipados por dominio/adapter |
| Trazas | tracing | Eventos estructurados por operación/fase |
| HTTP | ureq (tls, sin features por defecto) | Consulta API y descarga streaming de IPSW |
| ZIP | zip | Inspección de BuildManifest.plist sin extracción completa |
| Temp | tempfile | Archivos temporales seguros y rename atómico |
| udev | udev (opcional) | Suscripción a eventos USB/kernel en Linux |
| plist | plist (opcional) | Lectura de Info.plist, Manifest.plist, BuildManifest.plist |
| Rutas | directories | Resolver rutas XDG de datos/cache/config |

**Cliente HTTP:** se compara ureq (bloqueante en worker dedicado) frente a reqwest con runtime compatible; no se añade Tokio como runtime transversal automáticamente.

**Herramientas nativas del sistema (runtime, no del dominio):** `usbmuxd`, `libimobiledevice` + utilidades (`idevice_id`, `ideviceinfo`, `idevicepair`, `idevicebackup2`, `idevicerestore`, `ideviceenterrecovery`), `libirecovery`/`irecovery`. `idevicerestore` es binario crítico: fijar versión/commit y aplicar guard estricto no-erase.

**Enfoques descartados para la ruta crítica:** crate `idevice` Rust (0.1.x) como backend completo (software de investigación, cambios incompatibles), bindings FFI no auditados, Tokio/async-trait/SQLite/ORM/plugin runtime como requerimiento inicial, `anyhow` en el dominio.

---

## 7. Dependencias nativas

| Componente | Uso | Clasificación |
|------------|-----|---------------|
| usbmuxd | Multiplexación USB con iOS | Dependencia nativa obligatoria (host) |
| libimobiledevice + utilidades | Discovery, info, pairing, backup | Dependencia nativa obligatoria (host) |
| idevicerestore | Actualización/restauración IPSW | Binario crítico; versión/commit auditado, guard no-erase |
| libirecovery / irecovery | Estados recovery/DFU | Requerido por entorno de restauración |
| libudev | Monitor de dispositivos Linux | Runtime del crate `udev` |
| libplist, libusbmuxd, libimobiledevice-glue, libtatsu | Pila nativa | Paquetes de la distribución o build reproducible controlado |
| libzip, libcurl, OpenSSL/libssl, zlib, libusb | Build/runtime del stack de restauración | Responsabilidad del binario nativo, no duplicar en Rust |

Distinción para el empaquetado:
- **Dependencias de runtime:** resueltas por el gestor de paquetes (`.deb`) o detectadas en el host (`.AppImage`).
- **Bibliotecas/helper ejecutables de la app:** incluidas en el AppImage cuando licencias y restricciones técnicas lo permitan.
- **Servicios gestionados por el host:** `usbmuxd` y sus reglas udev/systemd son propiedad del paquete oficial; la app nunca los duplica ni compite con ellos.
- **Dependencias de build-time:** herramientas para compilar `.deb` y AppImage (no runtime).

---

## 8. Requerimientos de empaquetado (packaging)

### 8.1 `.deb` (Debian/Ubuntu)

- Usar el gestor de paquetes del SO para resolver e instalar las dependencias nativas requeridas.
- Declarar `usbmuxd` como dependencia obligatoria tras verificar nombres y versiones exactos en cada release objetivo.
- Generar dependencias de bibliotecas dinámicas mediante `dpkg-shlibdeps`; revisar `Depends`, `Recommends`, `Breaks`, `Conflicts` por target.
- Incluir el helper de `idevicerestore` auditado en `libexec` privado; no depender de una versión sin validar del PATH.
- Mantener scripts de mantenedor mínimos, idempotentes y no interactivos. No descargar dependencias, compilar fuentes ni contactar Internet desde `postinst`. No ejecutar la app como root.
- No instalar ni habilitar un segundo daemon `usbmuxd`; el paquete oficial `usbmuxd` es propietario de su servicio, socket, usuario y reglas udev.
- Eliminar limpiamente solo archivos del propio paquete; nunca tocar pairing records ni datos/backups del usuario durante upgrade/remove.

### 8.2 `.AppImage` (portable)

- Artefacto portable de una sola aplicación (AppRun, escritorio/iconos, ejecutables auxiliares, bibliotecas privadas).
- `usbmuxd` fuera del payload: es un daemon del host ligado al acceso USB, udev y permisos. Usar el socket del sistema; nunca iniciar una segunda instancia por defecto.
- `HostIntegrationChecker`: detección read-only de `usbmuxd`, socket, servicio, reglas/permisos USB y pairing.
- Si falta `usbmuxd`, ofrecer botón explícito "Instalar integración USB" solo cuando PackageKit D-Bus esté disponible y su backend anuncie la operación. Consultar paquetes candidatos, simular/resolver si el backend lo permite, mostrar resumen antes de `InstallPackages`. La transacción usa PackageKit/PolicyKit; no ejecutar comandos de shell ni `sudo`.
- PackageKit es opcional. Si no existe, el AppImage no instala paquetes: muestra el paquete requerido y las instrucciones verificadas, sin afirmar que el host está configurado.
- Allowlist de package IDs/nombres por distribución; PackageKit no recibe nombres derivados de texto remoto o entrada arbitraria.
- Build en el sistema base más antiguo soportado; inventario explícito de bibliotecas incluidas/excluidas. No empaquetar `glibc`, kernel, drivers GPU ni suplir el stack gráfico del host.

### 8.3 Regla de producto

- `.deb` = dependencia resuelta automáticamente por APT.
- `.AppImage` = aplicación portable + diagnóstico del host + instalación opcional vía PackageKit si está disponible.
- La promesa "instalación automática en todas las distribuciones" no se atribuye al AppImage por sí solo.

---

## 9. Estrategia de pruebas y TDD

El flujo es RED → GREEN → REFACTOR → VERIFY. Toda característica debe incluir pruebas para: operación normal, límites, entrada inválida, manejo de errores, cancelación, fallo parcial, comportamiento no soportado, invariantes de seguridad y escenarios de regresión.

### 9.1 Unit tests (sin hardware ni red)

- Normalización/validación de `ProductType`, board y build.
- Parsing de JSON del catálogo: campos ausentes, hash mal formado, URL no HTTPS, `identifier` discrepante, lista vacía.
- Selección y orden de firmware por fecha/versión/build; `signed=false` nunca habilita update.
- SHA-256 correcto/incorrecto, tamaño incompleto, checksum ausente.
- Inspección de `BuildManifest.plist`, compatibilidad producto/board, presencia/ausencia de `Customer Upgrade Install` y ramdisk `Update`.
- Estado de operación, transiciones permitidas/prohibidas, reglas de consentimiento.
- Tokens de autorización: operación exacta, caducidad, reutilización.
- Generación de directorios de backup: colisiones, zona horaria, nombres seguros, no sobrescritura.
- Estados `Partial`, `Complete`, `Corrupt`, `Incompatible`, `Encrypted`, `Unknown` del catálogo de backups.
- Clasificación de errores nativos y reglas de recuperación: nunca auto-erase/auto-restore.

### 9.2 Contract tests de procesos

Inyectar `ProcessRunnerPort` con ejecutables falsos que reproduzcan: binario ausente, versión no soportada, permiso denegado, salida válida/parcial, stderr no UTF-8, exit code distinto de cero, proceso colgado, cierre inesperado, desconexión del dispositivo, timeout, output que cambia entre versiones, progreso incremental, mensajes con UDID/password/rutas sensibles (redacción), invocación prohibida de `--erase`/`--remove`/`--system`.

### 9.3 Integration tests

- Servidor HTTP local simulado para catálogo, descarga, redirects, truncamiento, timeout, cancelación y checksum equivocado.
- Fixtures de IPSW/ZIP pequeños: manifiestos controlados, corruptos, maliciosos, compatibles/incompatibles.
- Directorios de backup ficticios: estructuras reconocibles/no reconocibles, cifrados y sin cifrar.
- Filesystem temporal: fallo de disco, poco espacio, symlinks, permisos, proceso interrumpido, rename atómico.
- Fake USB/device adapter: conectar, desconectar, reenumerar, pairing requerido, device locked, Recovery, DFU.
- Concurrencia: no permitir dos operaciones mutantes sobre el mismo dispositivo.

### 9.4 GPUI Kit UI integration tests

Tests headless de GPUI Kit para: dashboard sin dispositivo, dispositivo detectado/desconectado, estados de pairing/trust, lista/orden de backups, diálogo de restauración, lista de firmwares, consentimientos de red, prohibición de avanzar sin consentimiento, progreso, cancelación segura, panel de recuperación, accesibilidad/teclado/foco.

### 9.5 E2E sin iPhone físico

`FakeDeviceLab` que sustituya dispositivos, herramientas, USB y TSS por adaptadores falsos. Recorrer flujo completo desde GPUI hasta application/puertos (las 10 secuencias del plan ODD).

### 9.6 Hardware-in-the-loop (obligatorio antes de release)

Tests simulados no demuestran seguridad del stack USB/firmware real. Antes de etiquetar v1.0.0 con actualización habilitada, ejecutar matriz controlada con dispositivos de prueba dedicados: backup/restore compatible, upgrade no-erase, reenumeración, recovery, fallos de conexión en dispositivos representativos de cada familia declarada soportada. Si no hay equipo real o no se demuestra la ruta no-erase, publicar v1.0.0 con actualización deshabilitada.

**Nunca realizar operaciones destructivas de dispositivo en unit tests ni CI.**

---

## 10. Secuencia de fases ODD

| Fase | Objetivo | Gate de salida |
|------|----------|----------------|
| ODD-00 | Contrato de producto, límites de seguridad, baseline (incluir estrategia `.deb` + `.AppImage`, PackageKit opcional, matriz distro/release/arquitectura) | Product contract completo, riesgos explícitos, ninguna promesa imposible en UI/docs |
| ODD-01 | Spike toolchain, GPUI y herramientas nativas (compilar GPUI mínimo en Linux, verificar versiones de herramientas nativas, auditar `idevicerestore`) | App mínima compila en Linux; herramientas detectables |
| ODD-01.5 | Packaging y host integration spike (`.deb` en imagen limpia, AppDir/AppImage, PackageKit D-Bus, matrix distro) | Demostrado qué resuelve APT, qué se incluye en AppImage, qué requiere el host |
| ODD-02 | Dominio, puertos y coordinador de operaciones | Domain/application compilan y prueban sin GPUI, USB ni red |
| ODD-03 | Detección e identificación (udev + libimobiledevice, estados de dispositivo) | Estados deterministas sin hardware; diagnóstico para dependencias faltantes |
| ODD-04 | Backups, catálogo e importación/restauración | Backups completos distinguibles de parciales; inválidos nunca como opción de restore |
| ODD-05 | IPSW API, descarga y preflight | Ningún IPSW no verificado o incompatible llega al puerto de actualización |
| ODD-06 | Actualización no-erase y recuperación | No se habilita actualización si una ruta puede elegir erase silenciosamente; gate HIL pendiente |
| ODD-07 | GPUI Kit y flujos E2E | Todos los flujos clave recorribles sin hardware; ningún botón salta gates de aplicación |
| ODD-08 | Hardening, CI y release | v1.0.0 gate: no critical/high pendientes, CI y E2E pasan, `.deb` instala en targets limpios, AppImage arranca, PackageKit opcional, actualización deshabilitada si no supera gate HIL/estricto |

---

## 11. Criterios de aceptación de release v1.0.0

1. La app detecta conexión/desconexión y estados soportados del iPhone sin bloquear la UI.
2. Identifica `ProductType`, versión y build; consulta firmware del producto correcto.
3. Crea backup con nombre único y orden cronológico; no lista un backup parcial como válido.
4. Importa y valida un backup manual compatible; restaurar exige confirmación explícita y preserva el origen.
5. Consulta catálogo IPSW solo con autorización del usuario.
6. Descarga e inspecciona firmware, verifica tamaño y SHA-256 antes de habilitar update.
7. No flashea IPSW que no coincida exactamente con el dispositivo/board o carezca de ruta Customer Upgrade Install/Update verificada.
8. No tiene ruta automática `--erase`, `--remove`, `--system` ni restore compensatorio.
9. Cada petición de red y cada mutación del dispositivo atraviesa un gate de autorización en application layer.
10. Fallos/interrupciones generan reporte accionable; ninguna operación fallida se presenta como exitosa.
11. Toda la lógica crítica tiene unit, integration y E2E con fakes; los tests UI de GPUI corren headless.
12. La actualización queda desactivada en release si el binario estricto o la matriz HIL no han demostrado el comportamiento requerido.
13. Se producen `.deb` para los targets Debian/Ubuntu declarados, con dependencias APT verificadas en instalaciones limpias.
14. Se produce un `.AppImage` que incluye todos los helpers y bibliotecas privadas admitidas, y pasa tests de arranque/operación en Arch Linux y al menos un target Ubuntu.
15. El `.deb` no instala una segunda instancia de `usbmuxd` ni modifica su servicio; usa el paquete oficial del host y su integración udev/systemd.
16. El AppImage detecta host integration ausente; si PackageKit está presente y soporta instalación, muestra la transacción, solicita consentimiento y usa PolicyKit. Si no está presente, muestra instrucciones sin ejecutar comandos privilegiados.
17. No hay shell-outs a `sudo`, `apt`, `pacman` o `dnf` desde el flujo normal de aplicación.

---

## 12. Riesgos abiertos (decisiones pendientes)

- Qué releases concretas de Debian y Ubuntu soportará el `.deb`, y qué distros se validarán con AppImage.
- Si PackageKit estará soportado como opción automática en las distros objetivo o si alguna requerirá instrucciones manuales.
- Qué conjunto de bibliotecas nativas se empaqueta dentro de AppImage y cuál se obtiene mediante APT en `.deb`; documentar el ABI mínimo y el build baseline.
- Cómo se verifican cambios de nombres/versiones de paquetes nativos en cada release Debian/Ubuntu sin fijar dependencias no disponibles.
- Si se mantiene un fork/patch de `idevicerestore` o se desarrolla un ejecutable/adapter más estricto (licencia, mantenimiento, CI).
- Qué familias de iPhone/iOS se soportan inicialmente. "Todos los iPhone" no debe asumirse.
- Cómo probar el manejo de passwords de backup sin exponerlos en argv, environment, logs o process list.
- Cómo reconocer con precisión un backup externo de Finder/Apple Devices y qué formatos/versiones están soportados.
- Qué nivel de validación es suficiente para mostrar `Backup verified` sin confundir integridad local con restaurabilidad garantizada.
- Qué condiciones de alimentación, espacio en disco y estabilidad USB se exigen antes del update.
- Qué política se usa si el servicio TSS rechaza el build después de que el usuario autorizó la conexión.
- Qué dispositivos dedicados se usarán para pruebas HIL y qué matriz representa el soporte declarado.

Cada riesgo abierto debe resolverse mediante un ADR antes de cerrar la fase ODD que lo toque.

---

## 13. Referencias principales

- Rust 1.100.1: https://blog.rust-lang.org/2026/11/27/Rust-1.100.1/
- GPUI Kit: https://github.com/longbridge/gpui-kit
- GPUI Kit docs: https://gpui-kit.com/docs/
- GPUI Kit testing: https://gpui-kit.com/docs/test/
- libimobiledevice: https://libimobiledevice.org/docs/libimobiledevice/latest/
- `idevicebackup2` manual: https://github.com/libimobiledevice/libimobiledevice/blob/master/docs/idevicebackup2.1
- `idevice` crate status: https://docs.rs/crate/idevice/0.1.50
- `idevicerestore`: https://github.com/libimobiledevice/idevicerestore
- `idevicerestore` manual: https://github.com/libimobiledevice/idevicerestore/blob/master/docs/idevicerestore.1
- `idevicerestore` source: https://github.com/libimobiledevice/idevicerestore/tree/master/src
- IPSW.me v4: https://api.ipsw.me/v4/device/{identifier}?type=ipsw
- Apple backup contents: https://support.apple.com/en-us/108771
- Apple failed update/restore: https://support.apple.com/en-us/118106
- Keep a Changelog: https://keepachangelog.com/en/1.1.0/
- SemVer: https://semver.org/spec/v2.0.0.html
- Debian package dependencies: https://www.debian.org/doc/manuals/debian-reference/ch02.en.html#_package_dependencies
- Debian maintainer scripts: https://www.debian.org/doc/debian-policy/ch-maintainerscripts.html
- AppImage concepts: https://docs.appimage.org/introduction/concepts.html
- AppImage best practices: https://docs.appimage.org/reference/best-practices.html
- PackageKit: https://www.freedesktop.org/software/PackageKit/doc/introduction.html
- Arch libimobiledevice: https://archlinux.org/packages/extra/x86_64/libimobiledevice/
- Arch usbmuxd: https://archlinux.org/packages/extra/x86_64/usbmuxd/

---

## 14. Notas de consolidación (v1 → v2)

- **v2 añade la estrategia de distribución explícita**: `.deb` para Debian/Ubuntu (APT resuelve `Depends`) y `.AppImage` portable para otras distros (Arch incluida), con PackageKit como adaptador opcional de instalación de host y fallback a instrucciones. v1 solo mencionaba los artefactos sin detallar la estrategia.
- **v2 aísla del MVP**: paquete nativo Arch (`.pkg.tar.zst`) o RPM como artefactos oficiales de v1.0.0 (EX-09).
- **v2 refuerza seguridad**: sección 5.3 prohíbe expresamente ejecutar `sudo`, `apt`, `pacman`, `dnf` ni scripts de shell desde la app.
- **v2 añade fases**: ODD-00 (estrategia de distribución, matriz distro/release/arquitectura) y ODD-01.5 (packaging y host integration spike).
- **v2 añade criterios de aceptación**: 13-17 (packaging, `.deb`, `.AppImage`, `usbmuxd`, PackageKit, shell-outs).
- Todo lo demás se preserva sin cambios de v1.
