fn main() {
    // Los comandos que la página (vida.hifururu.com) puede pedirle a la app. Las páginas remotas solo pueden usar
    // los que estén declarados aquí y permitidos en capabilities/remoto.json.
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(&[
                "abrir_principal",
                "abrir_ameth",
                "panel_ameth",
                "avisar",
                "ajustar_isla",
                "arrastrar_isla",
                "companera_archivo",
                "zona_companera",
                "arrastrar_companera",
                "ventana_activa",
                "suspender",
                "ejecutar",
                "programas_conocidos",
                "modo_cine",
                "isla_pregunta",
                "ordenar_descargas",
                "para_lifeos",
                "leer_archivo",
                "archivo_subido",
                "sonar",
                "abiertos",
                "companera_categorias",
                "companera_globo",
                "companera_estado",
            ])),
    )
    .expect("no se pudo preparar la app");
}
