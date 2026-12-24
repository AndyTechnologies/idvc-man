# iPhone Manager para Linux — Informe de viabilidad y especificación MVP v1.0.0

**Fecha de investigación:** 23 de diciembre de 2026  
**Plataforma inicial:** Linux  
**Stack de producto:** Rust 1.100.1+ · GPUI Kit  
**Arquitectura:** Hexagonal / Ports and Adapters  
**Método de ejecución:** TDD, RED–GREEN–REFACTOR, gates ODD  
**Principio rector:** protección de los datos del usuario por encima de la disponibilidad de una operación.  
**Distribución v1:** `.deb` para Debian/Ubuntu y `.AppImage` como variante portable para otras distribuciones, incluida Arch Linux, con integración del host mediante PackageKit cuando esté disponible.

---

## 1. Resumen ejecutivo

El MVP es técnicamente realizable con el ecosistema de `libimobiledevice`, `usbmuxd` e `idevicerestore`, y con `ipsw.me` como catálogo externo de firmware. GPUI Kit resulta adecuado para la aplicación de escritorio y aporta pruebas de integración de UI sin depender de un iPhone físico.

Hay una modificación obligatoria del contrato de producto: **no es técnicamente honesto prometer que una actualización iOS nunca será destructiva ni que cualquier fallo permitirá restaurar automáticamente el estado exacto anterior**. `idevicerestore` realiza normalmente una actualización preservando los datos, pero su documentación advierte que puede efectuar una restauración con borrado si el IPSW no contiene la variante `Customer Upgrade Install`. Además, Apple documenta escenarios en los que la recuperación del dispositivo requiere restaurarlo y finalizar en la pantalla de configuración inicial. No existe una transacción reversible que cubra todos los estados del firmware, el hardware, la firma de Apple y los datos del usuario.

Por tanto, el MVP debe adoptar un **modo estricto de actualización no-erase**:

1. Nunca pasar `--erase`.
2. No confiar únicamente en omitir `--erase`: inspeccionar el IPSW y verificar la variante de actualización y los componentes requeridos.
3. Modificar o envolver la integración de `idevicerestore` para que aborte en vez de recurrir a una ruta de borrado. Si no puede demostrarse ese comportamiento con pruebas del binario exacto distribuido, la actualización no se habilita.
4. Exigir un backup reciente, estructuralmente validado y con sus límites explicados antes de actualizar.
5. Si falla una actualización una vez iniciada la escritura, nunca ejecutar automáticamente una restauración con borrado ni restaurar un backup. Detectar el estado, conservar evidencias y presentar un flujo de recuperación con autorización explícita.

El compromiso verificable del producto debe ser: **la aplicación nunca inicia voluntariamente una ruta de borrado y aplica controles fail-closed para reducir el riesgo; no puede garantizar que un fallo de firmware, hardware o comunicación preserve los datos ni que el dispositivo vuelva automáticamente al estado anterior**.

La distribución también forma parte del contrato del MVP. Se publicarán dos variantes del mismo release: un `.deb` para sistemas Debian/Ubuntu, donde APT resolverá las dependencias nativas declaradas por el paquete, y un `.AppImage` portable para otras distribuciones. El `.AppImage` no puede declarar dependencias del gestor de paquetes del host: incluirá las bibliotecas y herramientas de espacio de usuario que no deban pertenecer al sistema, pero `usbmuxd` y las reglas/permisos USB seguirán siendo integración del host. Cuando PackageKit esté instalado y su backend soporte la operación, la aplicación ofrecerá un asistente de instalación mediante D-Bus y PolicyKit; de lo contrario mostrará instrucciones específicas de la distribución. Nunca ejecutará `sudo`, `apt`, `pacman` o scripts de shell arbitrarios desde la aplicación.

## 2. Alcance funcional del MVP

### 2.1 Incluido

- Detección de conexión y desconexión USB de iPhone.
- Detección de estados normal, bloqueado/no emparejado y recuperación/DFU cuando las herramientas instaladas permitan identificarlos.
- Lectura de `ProductType`, versión iOS, build y demás propiedades necesarias para identificar el dispositivo. El `ProductType` —por ejemplo, `iPhone15,2`— es la clave para consultar el catálogo IPSW.
- Emparejamiento/trust asistido por el usuario desde el propio iPhone. La aplicación no solicita ni almacena el código de desbloqueo del dispositivo.
- Creación de backups locales, inventario de backups propios e importación de carpetas de backup compatibles creadas externamente.
- Validación estructural e integridad local de los backups antes de presentarlos como restaurables.
- Restauración desde un backup propio o externo compatible, con confirmación explícita del dispositivo destino y de la operación.
- Consulta de firmwares del modelo actual desde `ipsw.me`.
- Selección del último firmware marcado como `signed` o de otra versión de la lista que siga marcada como `signed`.
- Descarga de IPSW mediante escritura temporal, cálculo de SHA-256, comparación con metadatos de confianza disponibles y publicación atómica del archivo verificado.
- Importación de IPSW descargado manualmente, inspección del contenido y comparación contra el checksum del catálogo cuando exista una coincidencia inequívoca.
- Preflight del IPSW para comprobar compatibilidad con el producto/board del dispositivo y presencia de la ruta de actualización que preserva datos.
- Actualización local con IPSW ya verificado, sujeta a una autorización de red separada para el servicio TSS de Apple.
- Registro de operaciones, fases, progreso, resultados, errores y recomendaciones de recuperación.
- Consentimiento previo y explícito para cada operación que genere tráfico de red.
- Confirmación explícita para restauraciones, cambios de cifrado del backup y cualquier operación con riesgo de pérdida de datos.

### 2.2 Fuera del MVP

- Downgrade a firmware no firmado, SHSH blobs, jailbreak, custom firmware o bypass de Activation Lock.
- Sincronización de música/fotos/archivos, gestión de aplicaciones, mensajería, shell remoto o exploración completa del filesystem.
- Backup de iCloud o de servicios en la nube.
- Desencriptado, recuperación o eliminación de contraseñas de backups cuyo password se desconozca.
- Restauración automática del dispositivo después de un fallo de actualización.
- Promesa de backup completo de todo el estado del iPhone o de compatibilidad universal entre generaciones de dispositivos/iOS.
- Actualizaciones automáticas, comprobaciones de firmware en background, telemetría o cualquier petición de red no iniciada por una acción explícita del usuario.
- Soporte para Windows/macOS en v1.0.0; la arquitectura no debe impedir añadirlos después.
- Paquete nativo Arch (`.pkg.tar.zst`) o RPM como artefactos oficiales de v1.0.0; se mantienen fuera del alcance porque los entregables acordados son `.deb` y `.AppImage`.

## 3. Investigación de capacidades

### 3.1 Detección y comunicación con el dispositivo

`libimobiledevice` ofrece herramientas como:

- `idevice_id`: lista dispositivos conectados.
- `ideviceinfo`: consulta propiedades del dispositivo.
- `idevicepair`: administra el emparejamiento entre host y dispositivo.
- `idevicebackup2`: crea y restaura backups.
- `ideviceenterrecovery` y herramientas relacionadas: operan con determinados estados de recuperación.

La API C de libimobiledevice incluye suscripción a eventos de alta/baja de dispositivos (`idevice_events_subscribe`) y enumeración de los dispositivos disponibles. En Linux, `usbmuxd` administra la multiplexación de las conexiones USB y es parte esencial del camino de comunicación. `idevicerestore` documenta que necesita `usbmuxd` correctamente instalado/configurado para la operación de restauración.

**Diseño recomendado:** usar un monitor `udev` como señal de hotplug y reconciliar periódicamente el resultado con `idevice_id`/libimobiledevice. No depender exclusivamente de un evento: el dispositivo puede reenumerarse al cambiar de modo, el daemon puede no estar activo o la autorización del usuario puede retrasar la detección. El estado visible debe derivarse de una reconciliación con el inventario real, no de asumir que un evento USB equivale a un iPhone listo.

El modelo debe identificarse con propiedades del protocolo de dispositivo, no sólo con VID/PID USB ni con el nombre comercial. Como mínimo guardar en memoria `ProductType`, `ProductVersion`, `BuildVersion`, UDID y, cuando sea accesible, datos de board/hardware. El UDID/serial no se debe incluir en logs; la UI debe poder mostrarlo parcialmente o permitir copiarlo bajo acción del usuario.

Requisitos operativos: el iPhone normalmente debe estar desbloqueado y aceptar “Trust This Computer”. La app debe explicar ese requisito y detectar el estado de pairing. No debe pedir al usuario su passcode.

### 3.2 Backups

`idevicebackup2` soporta operaciones `backup`, `restore`, `info` y `list`, y recibe un directorio como destino/origen. También expone opciones con impacto: `--copy` crea una copia del directorio del backup antes de restaurar; `--remove` elimina del dispositivo elementos que no se restauran; `--system` incluye archivos de sistema. El MVP no debe habilitar `--remove` ni `--system` por defecto. La restauración debe trabajar sobre una copia del backup de origen cuando sea viable.

Apple indica que un backup de ordenador contiene casi todos los datos y ajustes, pero no es una imagen íntegra del dispositivo: excluye, entre otros, contenido sincronizado o ya almacenado en iCloud, contenido de tiendas, Face ID/Touch ID, Apple Pay, Apple Mail y mapas offline. Actividad, Salud y Llavero requieren un backup cifrado. El backup cifrado necesita una contraseña que no se puede recuperar si se pierde.

**Política de backup:**

- Ofrecer backup cifrado como opción recomendada, explicando qué mejora y que la contraseña es irrecuperable.
- Activar/desactivar el cifrado del backup en el dispositivo es una modificación persistente y debe tener confirmación explícita independiente.
- Si el usuario elige un backup sin cifrar, mostrar qué categorías pueden quedar fuera.
- Nunca declarar un backup “completo” sólo porque `idevicebackup2` terminó con exit code 0. Marcarlo `Complete` sólo tras comprobar el resultado del proceso, metadatos estructurales esperados y una lectura/listado de validación; calcular hashes locales de sus ficheros para detectar corrupción posterior.
- “Integridad verificada” significa que los ficheros locales concuerdan con los hashes registrados y que la estructura es legible. No demuestra que Apple permita restaurar cada elemento ni que todos los datos del iPhone estén incluidos.

**Estructura sugerida:**

```text
$XDG_DATA_HOME/<app-id>/backups/
  2026-12-23/
    20261223T154023.123Z_iPhone15,2_<uuid>/
      apple-backup/          # carpeta nativa que consume idevicebackup2
      app-manifest.json      # metadatos propios; fuera de apple-backup/
      integrity.json         # hashes de ficheros; fuera de apple-backup/
      operation.json         # origen, timestamps, resultado y versión de la app
```

La carpeta de día se ordena por fecha; la carpeta interior incluye timestamp UTC y UUID para evitar colisiones del mismo día. La creación debe ser atómica (`create_dir`/`create_new`) y reintentar ante colisión. No usar el UDID como parte del nombre. Los backups interrumpidos quedan como `.partial` o en cuarentena y nunca aparecen en la lista de restauraciones disponibles.

**Restauración:** admitir sólo carpetas que pasen una inspección estructural y que `idevicebackup2 info/list` pueda reconocer. Mostrar versión, modelo origen, fecha, cifrado y limitaciones. Apple advierte que una copia puede requerir una versión iOS igual o más reciente que la del destino; la compatibilidad debe comprobarse y cualquier incertidumbre debe bloquear o degradar claramente la operación. Restaurar es una operación potencialmente destructiva: identificar el dispositivo destino, el backup seleccionado y los efectos antes de requerir una confirmación inequívoca.

### 3.3 Catálogo IPSW y `ipsw.me`

El endpoint v4 utilizado para firmware de un dispositivo es:

```text
GET https://api.ipsw.me/v4/device/{ProductType}?type=ipsw
```

La respuesta contiene un identificador de dispositivo y una lista de firmwares. El esquema documentado en clientes que consumen este endpoint incluye `version`, `buildid`, `sha1sum`, `md5sum`, `sha256sum`, `filesize`, `url`, `releasedate`, `uploaddate` y `signed`.

`ipsw.me` es un catálogo externo, no el servicio de firma de Apple. El campo `signed` representa el estado observado/publicado por el catálogo; puede quedar desactualizado. La autorización definitiva para instalar el firmware la decide el servicio TSS de Apple en el momento de la operación. Por tanto:

- Verificar que el `identifier` del JSON coincide exactamente con el `ProductType` solicitado.
- Parsear y validar versiones, fechas, tamaños, hashes y URL; rechazar campos mal formados.
- No confiar en el orden de la respuesta: ordenar por fecha/versionado y filtrar `signed == true`.
- Mostrar explícitamente que el estado de firma es una observación del catálogo y volver a consultar/validar justo antes de iniciar la instalación.
- Permitir escoger cualquier versión publicada como firmada para el modelo, pero abortar si TSS la rechaza. No prometer que una versión seguirá firmada entre la consulta y el flasheo.
- Permitir únicamente URLs HTTPS y redirecciones hacia hosts autorizados para la descarga Apple; no aceptar URLs arbitrarias recibidas de datos externos.

### 3.4 Descarga e integridad del IPSW

Para un firmware del catálogo:

1. Solicitar autorización de red antes de consultar/descargar.
2. Descargar a un fichero temporal `.part`, con streaming y progreso.
3. Comprobar tamaño esperado y calcular SHA-256 durante la descarga (y/o releer el fichero una vez cerrado).
4. Comparar con `sha256sum` del catálogo; si no existe un SHA-256 confiable, no habilitar el flasheo en el modo estricto v1.
5. Comprobar que el ZIP se puede inspeccionar sin extracción completa y que `BuildManifest.plist` corresponde al producto/board del dispositivo.
6. Sólo después de las verificaciones, hacer rename atómico al almacén de IPSW verificados y persistir el manifiesto de verificación.

Para un IPSW seleccionado manualmente, calcular el SHA-256 y compararlo con una entrada exacta del catálogo (mismo modelo/build/archivo). Mostrar hash calculado y esperado. Si no existe una referencia de confianza o no se puede asociar inequívocamente, se puede permitir inspeccionarlo, pero **no flashearlo en el perfil estricto de v1.0.0**. Un hash que el propio usuario introduce no autentica el origen del archivo; sólo permite comprobar coincidencia con ese valor.

No extraer de forma indiscriminada el ZIP. La inspección debe limitar número de entradas y tamaño descomprimido, rechazar rutas absolutas, `..`, enlaces y estructuras inesperadas. El firmware es un archivo externo de gran tamaño y debe tratarse como entrada no confiable.

### 3.5 Actualización del sistema y la imposibilidad de rollback garantizado

`idevicerestore` está diseñado para restaurar/actualizar firmware en iOS. Documenta que, por defecto, intenta una actualización que preserve los datos. La misma documentación advierte que, si el IPSW no contiene la variante `Customer Upgrade Install`, se realizará una restauración con borrado. Su README también advierte que la herramienta puede destruir datos irreversiblemente.

Esto significa que la regla “no pasar `--erase`” no es suficiente. Para v1:

- Inspeccionar `BuildManifest.plist` y comprobar que existe una `BuildIdentity` adecuada para el producto/board.
- Verificar la variante `Customer Upgrade Install` y la presencia del ramdisk `Update` junto con los componentes necesarios.
- Auditar el commit exacto de `idevicerestore` distribuido y comprobar su selección de identidad y ramdisk.
- Si la herramienta puede hacer fallback a `User`/erase, mantener un patch pequeño o una rama controlada que convierta ese fallback en error fatal. Mantener hash/commit del upstream, patch versionado y pruebas que fallen si el comportamiento cambia.
- Nunca usar `--erase` ni delegar selección implícita de firmware mediante `--latest`; pasar el IPSW exacto, ya seleccionado/verificado.
- No lanzar escritura si el backup no cumple la política, el modelo/board no coincide, el equipo está en un estado inesperado o la ruta de update no es demostrable.

Aunque todos esos prechecks pasen, un fallo de alimentación, cable, hardware, memoria, comunicación USB, firmware o servidor de Apple puede dejar el dispositivo en recovery/DFU o impedir que arranque. Apple documenta que ciertos fallos de actualización requieren entrar en recovery y restaurar el dispositivo. Esa restauración puede implicar borrar los datos.

**Política de recuperación que sí se puede implementar:**

- Antes de enviar el primer comando que escribe el firmware: abortar y dejar el dispositivo intacto si algún control falla.
- Una vez iniciada la fase de escritura: no ofrecer cancelación arbitraria del proceso ni ejecutar comandos compensatorios que puedan borrar datos.
- Al fallar: cerrar la operación con evidencia del paso alcanzado, error nativo, estado USB/modo actual y última información conocida del dispositivo.
- Si el dispositivo vuelve a modo normal, reconectarlo, volver a leer versión/build y comprobar el estado disponible sin afirmar que todos los datos están intactos.
- Si queda en recovery/DFU, mostrar pasos y opciones de recuperación con riesgos. Cualquier restore o recuperación que pueda borrar datos requiere aprobación separada.
- El usuario decide si restaurar desde un backup verificado. La aplicación nunca lo hace automáticamente.

La función de producto debería llamarse “recuperación asistida y protección de datos”, no “rollback garantizado”.

## 4. Arquitectura propuesta

### 4.1 Capas hexagonales

```text
┌──────────────────────────────────────────────────┐
│ Presentation / GPUI Kit                          │
│ Dashboard · Device · Backups · Firmware · Logs   │
└──────────────────────┬───────────────────────────┘
                       │ commands / view models
┌──────────────────────▼───────────────────────────┐
│ Application                                       │
│ Use cases · operation coordinator · policies     │
│ consent gates · exclusive device operation lock  │
└──────────────────────┬───────────────────────────┘
                       │ ports (traits/interfaces)
┌──────────────────────▼───────────────────────────┐
│ Domain                                            │
│ Device · Backup · Firmware · Operation · Consent  │
│ state machine · invariants · safety classifications│
└──────────────────────▲───────────────────────────┘
                       │ adapters implement ports
┌──────────────────────┴───────────────────────────┐
│ Infrastructure / Adapters                        │
│ libimobiledevice · usbmuxd/udev · idevicerestore  │
│ IPSW API + downloader · filesystem · process IO  │
└──────────────────────────────────────────────────┘
```

La capa de dominio/aplicación no debe importar GPUI, `plist` de un crate nativo, estructuras de libimobiledevice ni DTOs de `ipsw.me`. Las herramientas nativas son adaptadores reemplazables.

### 4.2 Organización de workspace sugerida

No crear un crate por cada entidad. Una separación inicial suficiente sería:

```text
crates/
  iphone-domain/          # modelos, invariantes, errores y estados puros
  iphone-application/     # casos de uso, puertos y coordinadores
  iphone-adapters/        # HTTP, fs, udev, CLI nativas y parsers
  iphone-gpui/            # shell desktop y presentación
```

Si durante la implementación los adaptadores crecen de forma independiente, separar `adapter-libimobiledevice`, `adapter-ipsw` y `adapter-idevicerestore` en crates diferentes mediante ADR. No hacerlo antes de que haya un motivo real.

### 4.3 Casos de uso principales

- `WatchForDevices`
- `IdentifyDevice`
- `PairDevice`
- `CreateBackup`
- `ListManagedBackups`
- `InspectExternalBackup`
- `RestoreBackup`
- `ListFirmwareForDevice`
- `InspectLocalIpsw`
- `DownloadAndVerifyIpsw`
- `PreflightFirmwareUpdate`
- `ExecuteNonErasingUpdate`
- `RecoverFailedUpdate`
- `GetOperationHistory`

### 4.4 Puertos

- `DeviceDiscoveryPort`
- `DeviceInfoPort`
- `PairingPort`
- `BackupPort`
- `BackupInspectionPort`
- `BackupCatalogPort`
- `FirmwareCatalogPort`
- `FirmwareDownloadPort`
- `IpswInspectionPort`
- `RestorePort`
- `ProcessRunnerPort`
- `FileSystemPort`
- `UsbEventPort`
- `NetworkConsentPort`
- `DestructiveApprovalPort`
- `ClockPort`
- `OperationJournalPort`

Los puertos deben exponer resultados tipados, progreso y fallos clasificados, no `std::process::Output` ni strings parseados dentro del dominio.

### 4.5 Estado y coordinación de operaciones

Una operación debe tener una máquina de estados explícita, por ejemplo:

```text
Created → Preflight → WaitingForConsent → WaitingForConfirmation
       → Running → Verifying → Succeeded
                          └→ Failed / Interrupted / RecoveryRequired
```

La actualización necesita subfases: `DeviceCheck`, `BackupCheck`, `FirmwareCheck`, `TssAuthorization`, `Prepare`, `Write`, `Reboot`, `Reconnect`, `PostVerify`. El diario de operaciones debe persistir antes/después de los pasos importantes para que, tras cerrar la app o reiniciar el PC, no se represente una operación interrumpida como completada.

Sólo una operación mutante por dispositivo a la vez. Impedir doble clic/reentrancia y bloquear backup/restore/update concurrentes contra el mismo dispositivo. La cancelación debe distinguirse: permitir cancelar consultas/descargas y backups en puntos seguros; una vez iniciada la escritura de firmware, no matar el proceso por un botón genérico de cancelar.

## 5. Política de consentimiento y seguridad

### 5.1 Internet

Toda operación de red debe pedir permiso antes de realizarla. No hacer peticiones ocultas al abrir la app.

Scopes sugeridos:

- `IpswCatalogQuery`: consulta a `api.ipsw.me`, con motivo y dispositivo.
- `IpswDownload`: descarga desde el host de firmware autorizado, tamaño esperado y checksum esperado.
- `AppleTssRequest`: autorización para que `idevicerestore` contacte con los servicios de firma de Apple durante la actualización.

El usuario debe poder rechazar sin que se inicie la operación. No ofrecer permisos permanentes por defecto. Si un flujo necesita varias conexiones separadas, informar qué servicios se contactarán y solicitar autorización antes de cada fase que vaya a usar la red.

Toda la conectividad de la app debe pasar por adaptadores controlados. La herramienta `idevicerestore` tiene su propio comportamiento de red para TSS; esa conexión debe estar descrita explícitamente en el consentimiento de actualización. No iniciar `idevicerestore` antes de dicho consentimiento.

### 5.2 Operaciones de riesgo

Cada caso de uso declara un nivel: `ReadOnly`, `Network`, `LocalWrite`, `DeviceMutation`, `PotentialDataLoss`. La capa de aplicación exige un token de aprobación ligado a la operación, dispositivo, firmware/backup seleccionado y vencimiento. No basta con un booleano enviado desde la UI.

| Operación | Consentimiento | Confirmación explícita |
|---|---|---|
| Detectar/leer dispositivo | No necesita Internet | No, salvo pairing del dispositivo |
| Consultar IPSW | Sí, por consulta | No adicional |
| Descargar IPSW | Sí, por descarga | Confirmar tamaño/espacio antes |
| Crear backup | No Internet por defecto | Confirmar cifrado si se altera el ajuste del dispositivo |
| Restaurar backup | No Internet por defecto (si herramienta no lo requiere) | Sí, siempre |
| Actualizar iOS | Sí: TSS de Apple | Sí, siempre; explicar riesgo residual |
| Recuperación/restore | Puede necesitar red | Sí, siempre; confirmar posible borrado |

### 5.3 Reglas de implementación de seguridad

- Ejecutar binarios con `Command::new` y argumentos separados. Nunca `sh -c` ni interpolación de strings.
- Allowlist de binarios/argumentos; resolver ruta y versión antes de operaciones sensibles.
- No ejecutar `sudo`, `apt`, `pacman`, `dnf` ni scripts de shell desde la app. La instalación nativa se resuelve por metadatos del `.deb` o, opcionalmente, por PackageKit D-Bus con autorización explícita del usuario y PolicyKit.
- No escribir reglas udev, instalar servicios, cambiar grupos ni iniciar/parar servicios privilegiados desde el proceso normal de la aplicación. En `.deb`, depender del paquete `usbmuxd` de la distribución y dejar que ese paquete gestione sus propias reglas/servicios. En `.AppImage`, detectar y diagnosticar la integración del host.
- Limpiar/restringir el entorno heredado de procesos (`env_clear` + allowlist de variables necesarias).
- No pasar passwords por argv ni escribirlos en logs. Verificar mediante spike cómo usar modo interactivo/PTY de `idevicebackup2`; no asumir que stdin piped equivale a terminal. No persistir passwords en v1.
- Sanitizar UDID, serial, nombres de usuario y rutas sensibles en logs/reportes exportados.
- No habilitar flags peligrosos de restauración (`--erase`, `--remove`, `--system`) en el camino de uso normal.
- Validar caminos, symlinks, ZIP entries, tamaños, redirects y contenido externo.
- Guardar el IPSW en cache con nombre derivado de SHA-256; el backup no se sobrescribe nunca.
- No publicar un backup parcial como restaurable.
- No restaurar automáticamente en respuesta a un error.
- No iniciar update si el backup requerido no ha pasado el nivel de verificación establecido.
- Mostrar de forma clara cuando una comprobación no se puede completar; incertidumbre debe bloquear, no aprobar.

## 6. Dependencias propuestas

Las versiones concretas deben fijarse en `Cargo.lock` después de probar su compilación con Rust 1.100.1 y el entorno Linux elegido. No declarar una dependencia sólo porque sea habitual.

### 6.1 Crates Rust de runtime

| Dependencia | Estado | Función/evidencia | Criterio de aceptación |
|---|---|---|---|
| `gpui-kit` | Obligatoria | GUI Rust nativa, componentes y testing headless de UI | Build Linux, interacción real de componentes, accesibilidad y tests headless |
| `serde` + `serde_json` | Obligatoria | Tipar y validar JSON de IPSW API y manifiestos propios | Fixtures de respuestas válidas/malformadas/versiones desconocidas |
| `thiserror` | Recomendada | Errores tipados por dominio/adapter sin filtrar strings de CLI | Errores clasificables y sin secretos |
| `sha2` | Obligatoria | Calcular SHA-256 de IPSW y ficheros de backup | Vectores conocidos, streams grandes, hash erróneo aborta |
| `plist` | Recomendada | Leer `Info.plist`, `Manifest.plist`, `BuildManifest.plist` | Fixtures reales anonimizadas y fuzz/parsing defensivo |
| `zip` | Recomendada, sujeta a spike | Inspeccionar `BuildManifest.plist` dentro del IPSW sin extracción completa | Límite de entradas/tamaño, path traversal y ZIP corruptos |
| `tempfile` | Recomendada | Archivos temporales con limpieza y creación segura | Interrupciones, colisiones y rename atómico |
| `uuid` | Recomendada | Identificador aleatorio por backup para evitar colisiones | Pruebas de nombre único + `create_dir` atómico |
| `time` | Recomendada | Timestamp UTC estable para carpetas/logs | Pruebas zona horaria y cambio de día |
| `tracing` | Recomendada | Eventos estructurados por operación/fase | Tests de redacción de UDID, passcode, password y rutas privadas |
| `tracing-subscriber` | Recomendada para la app | Configuración del subscriber y salida local | Rotación/límites de log; sin envío remoto |
| `udev` | Recomendada en Linux | Suscripción a eventos USB/kernel | Pruebas de clasificación, manejo de reconexión y compilación contra libudev |
| `directories` | Recomendada | Resolver rutas de datos/cache/config de aplicación | Respeto a XDG y permisos de usuario |
| `zeroize` o `secrecy` | Condicional | Reducir exposición de secretos en memoria | Sólo añadir si el flujo de password realmente mantiene secretos en memoria; no promete eliminación total de copias |
| `portable-pty` | Condicional | Interactuar con prompts interactivos de `idevicebackup2` sin passwords en argv | Añadir únicamente si se demuestra necesario y se prueba con el binario soportado |
| Cliente HTTP (`ureq` o `reqwest`) | Una sola opción, tras spike | Consulta API y descarga streaming de IPSW | TLS, redirect allowlist, cancelación, hash, progreso, timeouts y ausencia de bloqueo UI |

**Cliente HTTP:** para mantener simple la concurrencia, comparar un cliente bloqueante como `ureq` ejecutado en worker dedicado frente a `reqwest` con un runtime compatible. No añadir Tokio como runtime transversal automáticamente. La decisión depende de la integración real con el executor de GPUI Kit y de los tests de descarga; nunca bloquear el hilo de UI.

### 6.2 Herramientas y bibliotecas nativas del sistema

| Componente | Uso | Decisión |
|---|---|---|
| `usbmuxd` | Multiplexación y conexión USB con iOS | Dependencia nativa obligatoria para el flujo USB normal/recovery compatible |
| `libimobiledevice` + utilidades | Discovery, info, pairing, backup | Integración inicial mediante adaptador de procesos CLI auditado |
| `idevicerestore` | Actualización/restauración IPSW | Binario crítico; fijar versión/commit y aplicar guard estricto no-erase |
| `libirecovery` / `irecovery` | Identificar/gestionar estados de recovery/DFU | Requerido por el entorno de restauración; diagnosticar disponibilidad |
| `libusbmuxd`, `libplist`, `libimobiledevice-glue`, `libtatsu` | Dependencias de la pila nativa | Resolver mediante paquetes soportados de la distribución o build reproducible controlado |
| `libzip`, `libcurl`, OpenSSL/libssl, zlib, libusb | Dependencias de build/runtime del stack de restauración | No duplicarlas en Rust si ya son responsabilidad del binario nativo |
| `libudev` | Monitor de dispositivos Linux | Runtime de `udev` crate; documentar paquete de desarrollo/ejecución por distro |

No todas las distribuciones Linux empaquetan las mismas versiones. El instalador debe comprobar herramientas, versiones y permisos, y explicar cómo resolver una dependencia ausente. No alterar udev/systemd ni arrancar daemons con privilegios desde la app sin una decisión y un instalador separados.

### 6.3 Estrategia de distribución y dependencias del host

Los entregables de v1.0.0 serán dos formatos alternativos del mismo producto: `.deb` y `.AppImage`. No son equivalentes en la gestión de dependencias y no se debe ocultar esa diferencia.

| Tema | `.deb` (Debian/Ubuntu) | `.AppImage` (portable, p. ej. Arch) |
|---|---|---|
| Dependencias de runtime | Declaradas en `Depends`/`Recommends`; APT instala las dependencias necesarias al instalar el paquete | Las bibliotecas privadas y helper binaries se incluyen en el AppImage; las dependencias realmente pertenecientes al host se detectan |
| `usbmuxd` | Dependencia obligatoria del paquete si el flujo USB lo necesita; APT instala el paquete de la distribución | Requisito del host; se puede solicitar su instalación a través de PackageKit cuando existe backend compatible |
| `libimobiledevice` y dependencias | Preferir paquetes de la distribución cuando la versión pase la matriz de compatibilidad; usar `dpkg-shlibdeps` para dependencias ABI | Incluir la versión validada de `libimobiledevice`, `libusbmuxd`, `libplist`, `libtatsu`, glue y helpers que se necesiten, salvo bibliotecas base excluidas |
| `idevicerestore` | Incluir la build exacta auditada/estricta en `libexec` privado; no depender de una versión sin validar del PATH | Incluir la misma build auditada dentro del AppImage |
| udev/systemd | Depender del paquete `usbmuxd` y su integración oficial; no duplicar ni competir por su servicio | Dependen del host. No se escriben archivos privilegiados automáticamente desde el AppImage |
| Instalación interactiva | La realiza el gestor de paquetes; el usuario autoriza la transacción del `.deb` | Asistente opcional PackageKit D-Bus + PolicyKit; fallback a instrucciones documentadas |

#### `.deb`

- Crear paquetes dirigidos a versiones concretas soportadas de Debian y Ubuntu. No asumir que un único `.deb` puede utilizar los mismos nombres y versiones de paquetes en todas las releases.
- Generar las dependencias de bibliotecas dinámicas mediante `dpkg-shlibdeps` y revisar las relaciones `Depends`, `Recommends`, `Breaks` y `Conflicts` en cada target. Las dependencias necesarias para el funcionamiento USB no pueden quedar como `Suggests`.
- Declarar `usbmuxd` como dependencia obligatoria tras verificar el nombre y la relación exacta en cada repositorio objetivo. No fijar nombres/versiones por intuición: validarlos en imágenes limpias de cada release.
- Incluir el helper de `idevicerestore` auditado y su configuración privada. No ejecutar el binario del sistema encontrado por PATH. El resto de la pila nativa puede proceder de paquetes de distribución si las versiones pasan los contract tests.
- No instalar ni habilitar un segundo daemon `usbmuxd`. No crear un servicio systemd propio para él. El paquete oficial `usbmuxd` es propietario de su servicio, socket, usuario y reglas udev.
- Mantener los maintainer scripts mínimos, idempotentes y no interactivos. No descargar dependencias, compilar fuentes ni contactar Internet desde `postinst`. No solicitar credenciales del usuario ni ejecutar la aplicación como root.
- Eliminar limpiamente únicamente los archivos que pertenezcan a nuestro paquete; nunca tocar pairing records ni datos/backups del usuario durante upgrade/remove.

#### `.AppImage`

- Tratarlo como un artefacto portable de una sola aplicación, no como instalador de paquetes del host. Incluir AppRun, escritorio/iconos, ejecutables auxiliares y todas las bibliotecas privadas necesarias que no formen parte de la lista de bibliotecas base del target.
- Mantener `usbmuxd` fuera del payload: es un daemon del host ligado al acceso USB, udev y la política de permisos. Usar el socket del sistema y nunca iniciar una segunda instancia por defecto.
- Incluir un `HostIntegrationChecker` que detecte `usbmuxd`, socket, servicio, reglas/permisos USB y pairing. El chequeo es read-only y no cambia el sistema.
- Si falta `usbmuxd`, ofrecer un botón explícito **Instalar integración USB** sólo cuando PackageKit D-Bus esté disponible y su backend anuncie la operación necesaria. Consultar paquetes candidatos, simular/resolver la transacción si el backend lo admite y mostrar el resumen antes de invocar `InstallPackages`. La transacción usa PackageKit/PolicyKit; no se ejecutan comandos de shell ni `sudo`.
- Solicitar consentimiento explícito de red antes de una transacción que descargue paquetes y aprobación independiente para modificar el sistema. La operación debe usar sólo nombres de paquetes permitidos por una matriz revisada por distribución, exigir paquetes firmados/de repositorios confiables y volver a verificar el estado después de instalar.
- PackageKit es opcional y no está garantizado en todos los escritorios/instalaciones. Si no existe, el AppImage no instala paquetes por su cuenta: muestra el paquete requerido y las instrucciones verificadas, por ejemplo `usbmuxd` en Arch, con un botón para copiar el comando; no debe afirmar que el host está configurado.
- Construir en el sistema base más antiguo soportado y mantener un inventario explícito de bibliotecas incluidas/excluidas. No empaquetar `glibc`, kernel, drivers GPU, ni intentar suplir el stack gráfico del host. Probar X11/Wayland según la matriz GPUI soportada.

#### PackageKit y límites de automatización

PackageKit proporciona una interfaz D-Bus neutral entre distribuciones y utiliza backends de los gestores nativos, pero sus capacidades dependen del backend instalado. Por ello se tratará como adaptador opcional, no como dependencia incondicional ni como único método de instalación. No implementar un resolvedor propio ni ejecutar `apt`/`pacman` directamente. Si PackageKit no está presente, la UX degrada a instrucciones transparentes.

**Regla de producto:** `.deb` = dependencia resuelta automáticamente por APT; `.AppImage` = aplicación portable + diagnóstico del host + instalación opcional a través de PackageKit si está disponible. La promesa “instalación automática en todas las distribuciones” no se puede atribuir al AppImage por sí solo.

### 6.4 Crates y enfoques que no recomiendo para la ruta crítica

- **`idevice` Rust (0.1.x) como backend completo:** sus propias notas lo describen como software de investigación/desarrollo y advierten que puede haber cambios incompatibles en cada release menor hasta 0.2.0. Puede evaluarse en un spike no crítico, pero no debe controlar backups/restores/firmware en v1.
- **Bindings FFI no auditados:** no usar un wrapper sólo porque exponga la API; cualquier `unsafe` que pueda llegar a operaciones de borrado debe estar aislado y revisado.
- **Tokio, async-trait, SQLite, ORM, plugin runtime:** no son requisitos iniciales. Añadirlos sólo si una prueba concreta demuestra que el diseño no puede cumplir sus necesidades sin ellos.
- **`anyhow` en el dominio:** evitar perder clasificación de errores; usar errores tipados y añadir contexto en el borde.

### 6.5 Versiones y compilación

Rust 1.100.1 fue publicado el 27 de noviembre de 2026. Fijar `rust-toolchain.toml` a `1.100.1`, comprobar `cargo +1.100.1 test`/CI con ese toolchain y mantener `Cargo.lock`. No compilar con nightly salvo una excepción justificada y documentada.

GPUI Kit fija la familia compatible de GPUI y documenta soporte Linux, accesibilidad y pruebas de UI headless. Empezar con backend GPUI normal. No habilitar `gpui-fast` hasta que un benchmark en el hardware de referencia muestre una necesidad y la compatibilidad de todos los controles/operaciones esté validada.

## 7. Estrategia de pruebas y TDD

No disponer de un iPhone físico no debe impedir probar la lógica de aplicación, los flujos de error ni los contratos de herramientas. Sí impide demostrar por sí solo que una actualización real es segura en todos los dispositivos. Separar claramente tests simulados, contract tests con binarios reales y pruebas hardware-in-the-loop (HIL).

### 7.1 Unit tests (sin hardware ni red)

- Normalización/validación de `ProductType`, board y build.
- Parsing de JSON del catálogo, campos ausentes, hash mal formado, URL no HTTPS, `identifier` discrepante y lista vacía.
- Selección y orden de firmware por fecha/version/build; `signed=false` nunca habilita update.
- SHA-256 correcto/incorrecto, tamaño incompleto y checksum ausente.
- Inspección de `BuildManifest.plist`, compatibilidad de producto/board y presencia/ausencia de `Customer Upgrade Install` y `Update` ramdisk.
- Estado de operación, transiciones permitidas/prohibidas y reglas de consentimiento.
- Tokens de autorización asociados a una operación exacta, caducidad y reutilización.
- Generación de directorios de backup, colisiones, zona horaria, nombres seguros y no sobrescritura.
- Estados `Partial`, `Complete`, `Corrupt`, `Incompatible`, `Encrypted` e `Unknown` del catálogo de backups.
- Clasificación de errores nativos y reglas de recuperación: nunca auto-erase/auto-restore.

### 7.2 Contract tests de procesos

Inyectar `ProcessRunnerPort` y probar ejecutables falsos que reproduzcan:

- Binario ausente, versión no soportada, permiso denegado.
- Salida válida, salida parcial, stderr no UTF-8, exit code distinto de cero.
- Proceso colgado, cierre inesperado, desconexión del dispositivo y timeout.
- Output que cambia entre versiones de CLI.
- Progreso incremental y mensajes que contienen UDID/password/rutas sensibles para comprobar la redacción.
- Invocación prohibida de `--erase`, `--remove` o `--system` en flujos seguros.
- `idevicerestore` modificado/configurado para fallar si seleccionaría la ruta de erase.

### 7.3 Integration tests

- Servidor HTTP local simulado para catálogo, descarga, redirects, truncamiento, timeout, cancelación y checksum equivocado.
- Fixtures de IPSW/ZIP pequeños con manifiestos controlados, corruptos, maliciosos y compatibles/incompatibles.
- Directorios de backup ficticios con estructuras de Finder/iTunes reconocibles y no reconocibles, cifrados y sin cifrar.
- Filesystem temporal: fallo de disco, poco espacio, symlinks, permisos, proceso interrumpido y rename atómico.
- Fake USB/device adapter para conectar, desconectar, reenumerar, pairing requerido, device locked, Recovery y DFU.
- Pruebas de concurrencia: no permitir dos operaciones mutantes sobre el mismo dispositivo.

### 7.4 GPUI Kit UI integration tests

Usar los tests headless del propio GPUI Kit para verificar:

- Dashboard sin dispositivo, dispositivo detectado y desconectado.
- Estados de pairing/trust y errores de herramientas.
- Lista/orden de backups y filtro de backups no válidos.
- Diálogo de restauración con dispositivo y backup correctos.
- Lista de firmwares, firmado/no firmado y aviso de estado potencialmente desactualizado.
- Consentimientos de red y confirmaciones de riesgo.
- Prohibición de avanzar cuando el usuario rechaza/close el consentimiento.
- Progreso, cancelación segura, interrupción y panel de recuperación.
- Accesibilidad, teclado, foco y controles deshabilitados en operaciones críticas.

### 7.5 E2E sin iPhone físico

Construir un `FakeDeviceLab` que sustituya dispositivos, herramientas, USB y TSS por adaptadores falsos. El E2E debe recorrer el flujo completo desde GPUI hasta la aplicación/puertos, incluyendo:

1. Conectar iPhone simulado → identificar modelo → consultar IPSW local simulado.
2. Crear backup simulado → verificar → mostrar en la biblioteca.
3. Importar backup externo → validar → restaurar al dispositivo simulado con confirmación.
4. Descargar IPSW simulado → cortar red → reanudar/abortar → detectar hash corrupto.
5. Preflight incompatible → bloquear sin invocar flasher.
6. Rechazar consentimiento de red → verificar cero solicitudes.
7. Rechazar confirmación destructiva → verificar cero mutaciones.
8. Simular fallo en cada fase de actualización → verificar que no existe llamada automática a erase o restore.
9. Simular reconexión en Recovery/DFU y generar un informe reproducible.
10. Reiniciar la aplicación con una operación marcada como interrumpida → recuperar el journal sin marcarla como exitosa.

### 7.6 Hardware-in-the-loop obligatorio antes de release

Los tests simulados no pueden demostrar la seguridad del stack USB/firmware real. Antes de etiquetar v1.0.0 con actualización habilitada, ejecutar una matriz controlada con dispositivos de prueba dedicados, backups verificables y versiones/builds documentados. No experimentar con el teléfono principal de un usuario. Probar al menos backup/restore compatible, upgrade no-erase, reenumeración, recovery y fallos de conexión en dispositivos representativos de cada familia declarada soportada.

Si no se dispone de equipo de pruebas real o no se demuestra la ruta no-erase del binario distribuido, publicar v1.0.0 con detección, backups y catálogo/descarga IPSW, pero mantener el botón de actualización deshabilitado. La seguridad no se sustituye por una prueba simulada.

## 8. Interfaz de usuario propuesta

Navegación principal:

- **Device:** modelo, versión/build, conexión, pairing, batería/estado si disponible, capabilities y acciones compatibles.
- **Backups:** crear, cifrado, lista por fecha, estado de verificación, importar carpeta, inspeccionar y restaurar.
- **Firmware:** versiones disponibles, estado de firma del catálogo, versión instalada, build, tamaño, SHA-256 y estado de descarga/verificación.
- **Update:** resumen de compatibilidad, backup verificado, modo no-erase, servicio TSS requerido, riesgos residuales y confirmación final.
- **Operations:** progreso por fase, historial, errores nativos y reportes de recuperación.
- **Settings:** rutas de backup/cache, tools diagnostic, límites de red, logs y diagnósticos.

Los avisos no deben ocultarse en tooltips. Para actualizar, la vista previa final debe mostrar el nombre y tipo exacto del dispositivo, versión origen/destino, build, hash IPSW, estado firmado conocido, backup seleccionado y la afirmación explícita de que no se garantiza rollback ni ausencia total de pérdida ante fallos externos.

## 9. Plan de una sesión ODD

La sesión debe estar representada por un único artefacto, por ejemplo `odd/tasks/iphone-manager-mvp-v1.md`, con `Product Contract`, `Architectural Contract`, decisiones/ADRs, fases, gates, fixtures y reporte final. Las fases son secuenciales: no saltar a actualizar iOS mientras detección, backup y preflight no hayan superado sus gates.

Cada fase aplica RED → GREEN → REFACTOR: primero escribir tests que fallen, implementar el mínimo, mejorar diseño sin cambiar el contrato y volver a ejecutar todos los tests afectados. Los tests de regresión se agregan junto con cada bug, no al final.

### ODD-00 — Contrato de producto, límites de seguridad y baseline

**Trabajo**
- Inventariar el repositorio real, toolchain, sistema de paquetes y estado Git.
- Resolver y documentar el alcance exacto de `idevice-manager` de referencia. Si sus fuentes no están disponibles, no asumir ni copiar comportamiento.
- Documentar que rollback exacto y cero riesgo de pérdida son imposibles de garantizar.
- Definir qué quiere decir “backup verificado”, “update no-erase” y “estado recuperable”.
- Aceptar la política estricta: ningún fallback a erase y ninguna restauración automática.
- Aceptar los dos artefactos de release: `.deb` para Debian/Ubuntu y `.AppImage` para Linux portable.
- Documentar la diferencia de integración: APT resuelve `Depends`; AppImage no gestiona paquetes del host por sí mismo.
- Aceptar PackageKit como adapter opcional para el onboarding del AppImage; sin PackageKit, sólo diagnóstico e instrucciones.
- Definir inicialmente las distros/release/arquitecturas soportadas y no declarar compatibilidad Linux genérica sin matriz.

**Tests/evidencia**
- Matriz de funciones incluidas/excluidas y matrices de distro/paquete.
- ADR de garantía de datos/rollback.
- ADR de distribución: `.deb` + `.AppImage` y límites de instalación host.
- Modelo de amenazas y clasificación de operaciones, incluyendo instalación privilegiada de paquetes.

**Gate:** product contract completo, estrategia de distribución aprobada, riesgos explícitos y ninguna promesa imposible en UI/docs.

### ODD-01 — Spikes de toolchain, GPUI y herramientas nativas

**Trabajo**
- Fijar Rust 1.100.1 y compilar un proyecto mínimo GPUI Kit en Linux.
- Renderizar una vista y ejecutar un test headless de UI.
- Comprobar presencia/versiones de `usbmuxd`, `idevice_id`, `ideviceinfo`, `idevicepair`, `idevicebackup2`, `idevicerestore`, `irecovery`.
- Probar `idevicebackup2` con un backup de fixture, y evaluar el manejo de password por modo interactivo/PTY sin argv/env/logs.
- Auditar la versión/commit de `idevicerestore`; localizar y testar la rama de selección Customer Upgrade Install y su comportamiento cuando falta `Update` ramdisk.
- Comparar cliente HTTP, `zip` y monitor udev. Documentar coste y decisión de cada dependencia.

**Gate:** app mínima compila en el target Linux; herramientas detectables; ningún componente crítico se incorpora sólo por suposiciones.

### ODD-01.5 — Packaging y host integration spike

**Trabajo**
- Crear un `.deb` experimental en una imagen limpia de cada release Debian/Ubuntu objetivo. Verificar `Depends`/`Recommends` con APT, instalar sin dependencias previas y confirmar que APT instala el conjunto mínimo correcto.
- Construir un AppDir/AppImage de prueba con GPUI Kit, AppRun, helpers y biblioteca privada; inspeccionar dependencias ELF (`ldd`/`readelf`) y asegurar que no usa accidentalmente las bibliotecas del sistema desde rutas privadas incorrectas.
- Validar la integración oficial de `usbmuxd` en los targets: paquete, daemon/socket, udev rules, usuario/grupo y comportamiento tras conectar/desconectar. El paquete de la app no debe crear otro daemon.
- Prototipar detección PackageKit por D-Bus: backend, búsqueda de paquete, capacidades de resolución/instalación, PolicyKit, errores, cancelación y sistemas sin PackageKit. No añadir el cliente/adapter al producto hasta demostrar utilidad real en Arch y en al menos un target Debian/Ubuntu.
- Definir una allowlist de package IDs/nombres por distribución; PackageKit no debe recibir nombres derivados directamente de texto remoto o entrada arbitraria.
- Ejecutar install, upgrade, reinstall, remove y uninstall tests en máquinas/containers descartables; comprobar que los backups, pairing records y preferencias del usuario sobreviven.
- Seleccionar versiones y releases de base para compilar `.deb` y AppImage, arquitectura inicial (propuesta: x86_64), y documentar restricciones GLIBC/GPU/Wayland/X11.

**Tests/evidencia**
- Tests de paquete sobre imágenes limpias sin `usbmuxd`/libimobiledevice presentes.
- PackageKit fake D-Bus contract tests más una prueba de integración real cuando haya backend disponible.
- AppImage dependency audit y ejecución en al menos Arch Linux y Ubuntu.
- `dpkg-deb --info`, `dpkg-deb --contents`, instalación/actualización/desinstalación y verificación de scripts.

**Gate:** se demuestra qué resuelve APT, qué se incluye en AppImage y qué requiere el host. No se afirma que AppImage instale automáticamente dependencias en máquinas sin PackageKit.

### ODD-02 — Dominio, puertos y coordinador de operaciones

**Trabajo**
- Crear crates y módulos hexagonales mínimos.
- Definir `Device`, `Backup`, `Firmware`, `OperationPlan`, `ConsentGrant`, `ApprovalToken`, `RecoveryReport`.
- Implementar state machine y clasificaciones de riesgo.
- Añadir diario durable de operaciones y lock por dispositivo.
- Crear fakes de todos los puertos.

**Tests**
- Unit/property tests de transiciones, autorizaciones caducadas/reusadas y mutaciones concurrentes.
- Rechazo de operación si falta permiso o el dispositivo/backup no coincide con el plan aprobado.

**Gate:** domain/application se compilan y prueban sin GPUI, USB ni red.

### ODD-03 — Detección e identificación

**Trabajo**
- Implementar adapter udev + reconciliación libimobiledevice.
- Resolver pairing, locked, disconnected, recovery/DFU y reenumeración.
- Obtener ProductType/version/build sin guardar secretos en logs.

**Tests**
- Fakes de hotplug, pérdida de daemon, permisos y varios dispositivos.
- Contratos de salida de `idevice_id`/`ideviceinfo`.

**Gate:** estados de dispositivo deterministas, sin hardware para tests lógicos y con diagnóstico para dependencias faltantes.

### ODD-04 — Backups, catálogo e importación/restauración

**Trabajo**
- Implementar layout por día + timestamp UTC + UUID.
- Crear backup en staging y publicar sólo tras validación.
- Crear manifiesto e hashes externos a la carpeta nativa.
- Listar backups válidos/incompletos/corruptos/incompatibles.
- Importar carpeta externa read-only y restaurar desde una copia de trabajo.
- Confirmar explícitamente cambios en cifrado y restauraciones.

**Tests**
- Colisiones el mismo día, fallos de disco, desconexión, backup truncado, hashes erróneos, password incorrecto, fixture externo no soportado y reintento.
- Asegurar que no se invoca `--remove`/`--system` en defaults.

**Gate:** backups completos se distinguen de parciales y backups inválidos nunca aparecen como opción de restore.

### ODD-05 — IPSW API, descarga y preflight

**Trabajo**
- Implementar DTO para `/v4/device/{ProductType}?type=ipsw`.
- Solicitar autorización antes de consulta y descarga.
- Ordenar versiones por metadatos y mostrar `signed` con advertencia de estado temporal.
- Descargar a `.part`, calcular SHA-256, comprobar size y redirecciones, rename atómico.
- Inspeccionar BuildManifest y vincular ProductType/board/BuildIdentity.
- Importar IPSW local y exigir checksum conocido para habilitar el flasheo.

**Tests**
- Mock HTTP, respuestas manipuladas, hash incorrecto, URL host no permitido, IPSW de otro modelo/board, BuildManifest malicioso o incompleto.

**Gate:** ningún IPSW no verificado o incompatible puede llegar al puerto de actualización.

### ODD-06 — Actualización no-erase y recuperación

**Trabajo**
- Mantener un commit fijo y auditable de `idevicerestore`.
- Si el upstream permite fallback a erase, implementar patch estricto que falle antes de ese fallback.
- Construir una whitelist exacta de argumentos; no aceptar `--erase`, `--latest` o `--no-input` si suprimen prompts de seguridad.
- Exigir backup validado, alimentación/conexión estable declarada, firmware correcto y permisos de red/TSS.
- Registrar cada fase, reinicio/reconexión y resultado.
- Implementar recovery report; ninguna llamada compensatoria de erase/restore.

**Tests**
- BuildIdentity con `Customer Upgrade Install` presente/ausente; Update ramdisk presente/ausente; selección incorrecta; TSS reject; cable desconectado en fases simuladas; proceso muerto; app reiniciada; verificación post-update.
- Test de arquitectura que inspecciona los argumentos y bloquea `--erase`.

**Gate:** no se habilita actualización si una sola ruta puede elegir erase silenciosamente. Release gate HIL pendiente si no hay iPhones de prueba.

### ODD-07 — GPUI Kit y flujos end-to-end

**Trabajo**
- Construir dashboard, device, backups, firmware, update, operaciones e historial.
- Conectar únicamente a application use cases.
- Añadir consentimiento y confirmaciones en pantallas modales accesibles, con detalles de impacto.
- Ejecutar FakeDeviceLab de punta a punta.

**Gate:** todos los flujos clave se pueden recorrer sin hardware; ningún botón salta los gates de aplicación.

### ODD-08 — Hardening, CI y release

**Trabajo**
- Clippy/fmt/test; test de integración y UI; fuzz/property tests de parser y ZIP; análisis de dependencias/licencias.
- `cargo audit` y `cargo deny` o herramientas equivalentes, SBOM, reproducibilidad del binario nativo.
- Tests en distribuciones Linux objetivo y diagnóstico de `usbmuxd`/udev/permisos.
- Construir y validar el `.deb` con dependencias de APT por release soportada; no usar `postinst` para descargas ni instalaciones adicionales.
- Construir y validar el `.AppImage` con `linuxdeploy`/herramienta equivalente, auditando bibliotecas incluidas/excluidas, RPATH, AppRun y ejecución Wayland/X11.
- Implementar onboarding read-only de host dependencies y, si el spike lo justifica, PackageKit D-Bus/PolicyKit como camino opcional de instalación. Incluir fallback de instrucciones por distro.
- Verificar que no se ejecuta `sudo`, `apt`, `pacman`, `dnf`, `sh -c` ni scripts privilegiados directamente desde el proceso de la app.
- Tests de instalación limpia, upgrade, downgrade permitido/no permitido, uninstall y rollback del paquete, verificando que no se eliminan backups, pairing records ni datos del usuario.
- SBOM y auditoría de licencias de todas las bibliotecas/helper binaries redistribuidos en AppImage y `.deb`.
- Revisión independiente de todos los flags sensibles y flujos de error.
- Ejecutar HIL sobre hardware dedicado antes de activar firmware update en release.

**Gate de v1.0.0:** no hay critical/high pendientes relacionados con datos o procesos privilegiados; CI y E2E pasan; el `.deb` instala en targets limpios y APT resuelve sus dependencias; el AppImage arranca sin bibliotecas privadas faltantes y comunica con el `usbmuxd` host cuando está preparado; PackageKit funciona donde se declara soportado y degrada a instrucciones donde no existe; documentación declara límites; actualización queda deshabilitada si no ha superado gate HIL/estricto.

## 10. Criterios de aceptación de v1.0.0

1. La app detecta conexión/desconexión y estados soportados del iPhone sin bloquear la UI.
2. Identifica `ProductType`, versión y build; consulta firmware del producto correcto.
3. Crea backup con nombre único y orden cronológico; no lista un backup parcial como válido.
4. Importa y valida un backup manual compatible; restaurar exige confirmación explícita y preserva el origen.
5. Consulta catálogo IPSW sólo con autorización del usuario.
6. Descarga e inspecciona firmware, verifica tamaño y SHA-256 antes de habilitar update.
7. No flashea IPSW que no coincida exactamente con el dispositivo/board o carezca de ruta Customer Upgrade Install/Update verificada.
8. No tiene ninguna ruta automática `--erase`, `--remove`, `--system` o restore compensatorio.
9. Cada petición de red y cada mutación del dispositivo atraviesa un gate de autorización en application layer.
10. Fallos/interrupciones generan un reporte accionable; ninguna operación fallida se presenta como exitosa.
11. Toda la lógica crítica tiene unit, integration y E2E con fakes; los tests UI de GPUI corren headless.
12. La actualización queda desactivada en release si el binario estricto o la matriz hardware-in-the-loop no han demostrado el comportamiento requerido.
13. Se producen `.deb` para los targets Debian/Ubuntu declarados, con dependencias APT verificadas en instalaciones limpias.
14. Se produce un `.AppImage` que incluye todos los helpers y bibliotecas privadas admitidas, y pasa tests de arranque/operación en Arch Linux y al menos un target Ubuntu.
15. El `.deb` no instala una segunda instancia de `usbmuxd` ni modifica su servicio; usa el paquete oficial del host y su integración udev/systemd.
16. El AppImage detecta host integration ausente; si PackageKit está presente y soporta instalación, muestra la transacción, solicita consentimiento y usa PolicyKit. Si no está presente, muestra instrucciones sin ejecutar comandos privilegiados.
17. No hay shell-outs a `sudo`, `apt`, `pacman` o `dnf` desde el flujo normal de aplicación.

## 11. Riesgos abiertos que el ODD debe resolver

- Qué releases concretas de Debian y Ubuntu soportará el `.deb`, y cuáles de Arch/otras distros se validarán con AppImage.
- Si PackageKit estará soportado como opción automática en las distros objetivo o si alguna requerirá instrucciones manuales; los backends/capacidades no son uniformes.
- Qué conjunto de bibliotecas nativas se empaqueta dentro de AppImage y cuál se obtiene mediante APT en `.deb`; documentar el ABI mínimo y el build baseline.
- Cómo se verifican cambios de nombres/versiones de paquetes nativos en cada release Debian/Ubuntu sin fijar dependencias no disponibles.
- Si se mantiene un fork/patch de `idevicerestore` o se desarrolla un ejecutable/adapter más estricto; el patch debe tener licencia, mantenimiento y CI.
- Qué familias de iPhone/iOS se soportan inicialmente. “Todos los iPhone” no debe asumirse.
- Cómo se prueba el manejo de passwords de backup sin exponerlos en argv, environment, logs o process list.
- Cómo se reconoce con precisión un backup externo de Finder/Apple Devices y qué formatos/versiones están soportados.
- Qué nivel de validación se considera suficiente para mostrar `Backup verified` sin confundir integridad local con restaurabilidad garantizada.
- Qué condiciones de alimentación, espacio en disco y estabilidad USB se exigen antes del update.
- Qué política se usa si el servicio TSS rechaza el build después de que el usuario autorizó la conexión.
- Qué dispositivos dedicados se usarán para pruebas HIL y qué matriz representa el soporte declarado.

## 12. Referencias principales

- Rust 1.100.1: https://blog.rust-lang.org/2026/11/27/Rust-1.100.1/
- GPUI Kit: https://github.com/longbridge/gpui-kit
- GPUI Kit — testing guide: https://gpui-kit.com/docs/test/
- GPUI Kit — docs: https://gpui-kit.com/docs/
- libimobiledevice utilities: https://libimobiledevice.org/docs/libimobiledevice/latest/
- libimobiledevice `idevicebackup2` manual: https://github.com/libimobiledevice/libimobiledevice/blob/master/docs/idevicebackup2.1
- `idevice` crate status: https://docs.rs/crate/idevice/0.1.50
- Debian package dependencies: https://www.debian.org/doc/manuals/debian-reference/ch02.en.html#_package_dependencies
- Debian maintainer scripts: https://www.debian.org/doc/debian-policy/ch-maintainerscripts.html
- AppImage concepts and dependency bundling: https://docs.appimage.org/introduction/concepts.html
- AppImage best practices: https://docs.appimage.org/reference/best-practices.html
- PackageKit D-Bus and cross-distro package management: https://www.freedesktop.org/software/PackageKit/doc/introduction.html
- PackageKit `InstallPackages` D-Bus method: https://www.freedesktop.org/software/PackageKit/doc/dbus-org.freedesktop.packagekit1.Transaction.html
- PackageKit Debian backend notes: https://wiki.debian.org/PackageKit
- Arch Linux `libimobiledevice` package: https://archlinux.org/packages/extra/x86_64/libimobiledevice/
- Arch Linux `usbmuxd` package/manual: https://archlinux.org/packages/extra/x86_64/usbmuxd/ · https://man.archlinux.org/man/extra/usbmuxd/usbmuxd.8.en
- `idevicerestore` README: https://github.com/libimobiledevice/idevicerestore
- `idevicerestore` manual: https://github.com/libimobiledevice/idevicerestore/blob/master/docs/idevicerestore.1
- `idevicerestore` source: https://github.com/libimobiledevice/idevicerestore/tree/master/src
- IPSW.me v4 endpoint: https://api.ipsw.me/v4/device/{identifier}?type=ipsw
- IPSW.me v4 response schema example/reference: https://pkg.go.dev/github.com/deploymenttheory/go-sdk-appleservices/apple_update_cdn/apple_update_cdn_api/firmware
- Apple — computer backup contents and exclusions: https://support.apple.com/en-us/108771
- Apple — failed update/restore and Recovery Mode: https://support.apple.com/en-us/118106

---

**Recomendación final:** aprobar el proyecto y el stack Rust + GPUI Kit, pero condicionar la función de actualización a un preflight estricto y un `idevicerestore` que no pueda degradar silenciosamente a erase. La característica diferenciadora no debe ser “actualizar a toda costa”; debe ser rechazar una operación antes de poner los datos del usuario en una situación que la aplicación no pueda controlar.
