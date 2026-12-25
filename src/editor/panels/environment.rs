use crate::editor::theme::MonuPalette;
use crate::engine::environment::{
    FeatureToggle, MonuEnvironmentRuntime, MonuEnvironmentSettings, SkyRenderMode, WeatherPreset,
};
use bevy::math::DVec3;
use bevy_egui::egui::{self, RichText};

pub fn draw_environment_sections(
    ui: &mut egui::Ui,
    env: &mut MonuEnvironmentSettings,
    runtime: &mut MonuEnvironmentRuntime,
    cam_world_pos: DVec3,
) {
    // 1. Быстрые пресеты погоды и времени
    section_header(ui, "🌦 Пресеты погоды и времени", "env_presets", true, |ui| {
        ui.horizontal_wrapped(|ui| {
            for preset in [
                WeatherPreset::ClearDay,
                WeatherPreset::GoldenHour,
                WeatherPreset::Overcast,
                WeatherPreset::Thunderstorm,
                WeatherPreset::MoonlitNight,
                WeatherPreset::Blizzard,
            ] {
                if ui.button(preset.label()).clicked() {
                    preset.apply_to(env);
                }
            }
        });
    });

    // 2. Модули и ползунки качества (Оптимизация под железо)
    section_header(ui, "⚡ Подсистемы и качество (GPU)", "env_quality", false, |ui| {
        egui::Grid::new("env_features_grid")
            .num_columns(3)
            .spacing([8.0, 6.0])
            .show(ui, |ui| {
                feature_row(ui, "Небо / Атмосфера", &mut env.features.sky);
                feature_row(ui, "Освещение и тени", &mut env.features.lighting);
                feature_row(ui, "Объёмные облака", &mut env.features.clouds);
                feature_row(ui, "Туман и лучи", &mut env.features.fog);
                feature_row(ui, "Ветер и порывы", &mut env.features.wind);
                feature_row(ui, "Осадки и молнии", &mut env.features.weather_fx);
            });
    });

    // 3. Время суток, Солнце, Луна и Небо
    section_header(ui, "☀ Цикл дня и ночи", "env_time", true, |ui| {
        prop_grid(ui, "grid_env_time", |ui| {
            prop_row(ui, "Время суток", |ui| {
                ui.horizontal(|ui| {
                    let h = env.time_of_day.floor() as u32;
                    let m = ((env.time_of_day.fract()) * 60.0) as u32;
                    ui.add(
                        egui::Slider::new(&mut env.time_of_day, 0.0..=23.99)
                        .custom_formatter(|v, _| {
                            let hh = v.floor() as u32;
                            let mm = (v.fract() * 60.0) as u32;
                            format!("{hh:02}:{mm:02}")
                        }),
                    );
                    let playing = env.time_speed > 0.01;
                    let btn_label = if playing { "⏸" } else { "▶" };
                    if ui
                        .small_button(btn_label)
                        .on_hover_text("Запустить / остановить ход времени")
                        .clicked()
                    {
                        env.time_speed = if playing { 0.0 } else { 600.0 };
                    }
                    ui.weak(format!("{h:02}:{m:02}"));
                });
            });

            prop_row(ui, "Скорость времени", |ui| {
                ui.add(
                    egui::DragValue::new(&mut env.time_speed)
                    .speed(10.0)
                    .range(0.0..=10_000.0)
                    .suffix("x"),
                );
            });

            prop_row(ui, "Режим неба", |ui| {
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut env.sky_mode, SkyRenderMode::CustomArtistic, "Artistic");
                    ui.selectable_value(&mut env.sky_mode, SkyRenderMode::BevyAtmosphere, "Atmosphere");
                    ui.selectable_value(&mut env.sky_mode, SkyRenderMode::Hybrid, "Hybrid");
                });
            });

            prop_row(ui, "Азимут орбиты", |ui| {
                ui.add(egui::Slider::new(&mut env.sun_azimuth_deg, -180.0..=180.0).suffix("°"));
            });

            prop_row(ui, "Широта (наклон)", |ui| {
                ui.add(egui::Slider::new(&mut env.latitude_deg, -85.0..=85.0).suffix("°"));
            });

            prop_row(ui, "Фаза луны", |ui| {
                ui.add(egui::Slider::new(&mut env.moon_phase, 0.0..=1.0).fixed_decimals(2));
            });

            prop_row(ui, "Яркость солнца", |ui| {
                ui.add(
                    egui::Slider::new(&mut env.max_sun_illuminance, 0.0..=100_000.0)
                    .logarithmic(true)
                    .suffix(" lx")
                    .fixed_decimals(0),
                );
            });

            prop_row(ui, "Оттенок зенита", |ui| {
                ui.color_edit_button_rgb(&mut env.sky_zenith_tint);
            });

            prop_row(ui, "Оттенок горизонта", |ui| {
                ui.color_edit_button_rgb(&mut env.sky_horizon_tint);
            });
        });
    });

    // 4. Объёмные облака
    section_header(ui, "☁ Объёмные облака (3D)", "env_clouds", true, |ui| {
        prop_grid(ui, "grid_env_clouds", |ui| {

            prop_row(ui, "Seed облаков", |ui| {
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(&mut env.clouds.seed).speed(1.0));
                    if ui.small_button("🎲").clicked() {
                        env.clouds.seed = env.clouds.seed.wrapping_mul(1664525).wrapping_add(1013904223);
                    }
                });
            });
            prop_row(ui, "Размер областей", |ui| {
                ui.add(egui::Slider::new(&mut env.clouds.region_scale, 0.03..=1.0).fixed_decimals(2));
            });

            prop_row(ui, "Покрытие", |ui| {
                ui.add(egui::Slider::new(&mut env.clouds.coverage, 0.0..=1.0).fixed_decimals(2));
            });
            prop_row(ui, "Плотность", |ui| {
                ui.add(egui::Slider::new(&mut env.clouds.density, 0.05..=2.0).fixed_decimals(2));
            });
            prop_row(ui, "Нижняя высота", |ui| {
                ui.add(egui::DragValue::new(&mut env.clouds.altitude).speed(25.0).range(100.0..=15_000.0).suffix(" м"));
            });
            prop_row(ui, "Толщина слоя", |ui| {
                ui.add(egui::DragValue::new(&mut env.clouds.thickness).speed(25.0).range(200.0..=10_000.0).suffix(" м"));
            });
            prop_row(ui, "Масштаб формы", |ui| {
                ui.add(egui::Slider::new(&mut env.clouds.shape_scale, 0.00005..=0.0015).fixed_decimals(5));
            });
            prop_row(ui, "Детализация краёв", |ui| {
                ui.add(egui::Slider::new(&mut env.clouds.detail_strength, 0.0..=1.0).fixed_decimals(2));
            });
            prop_row(ui, "Закручивание (Curl)", |ui| {
                ui.add(egui::Slider::new(&mut env.clouds.curl_speed, 0.0..=2.0).fixed_decimals(2));
            });
            prop_row(ui, "Silver Lining", |ui| {
                ui.add(egui::Slider::new(&mut env.clouds.silver_lining, 0.0..=1.5).fixed_decimals(2));
            });
            prop_row(ui, "Multi-Scattering", |ui| {
                ui.add(egui::Slider::new(&mut env.clouds.multi_scatter, 0.0..=1.5).fixed_decimals(2));
            });
            prop_row(ui, "Перистые (Cirrus)", |ui| {
                ui.add(egui::Slider::new(&mut env.clouds.cirrus_coverage, 0.0..=1.0).fixed_decimals(2));
            });
            prop_row(ui, "Тип форм (Слои/Башни)", |ui| {
                ui.add(egui::Slider::new(&mut env.clouds.cloud_type, 0.0..=1.0).fixed_decimals(2));
            });
            prop_row(ui, "Размытие краёв", |ui| {
                ui.add(egui::Slider::new(&mut env.clouds.edge_softness, 0.05..=1.0).fixed_decimals(2));
            });
            prop_row(ui, "Дымка в облаках", |ui| {
                ui.add(egui::Slider::new(&mut env.clouds.aerial_haze, 0.0..=1.0).fixed_decimals(2));
            });

            prop_row(ui, "Карта высот облаков", |ui| {
                ui.horizontal_wrapped(|ui| {
                    use crate::engine::environment::CloudHeightProfile;
                    ui.selectable_value(&mut env.clouds.height_profile, CloudHeightProfile::AutoMixed, "Смешанная");
                    ui.selectable_value(&mut env.clouds.height_profile, CloudHeightProfile::Cumulus, "Кучевые");
                    ui.selectable_value(&mut env.clouds.height_profile, CloudHeightProfile::Cumulonimbus, "Башни");
                    ui.selectable_value(&mut env.clouds.height_profile, CloudHeightProfile::Stratus, "Слоистые");
                });
            });
            prop_row(ui, "Дальность облаков", |ui| {
                ui.add(egui::Slider::new(&mut env.clouds.max_distance, 10_000.0..=80_000.0).suffix(" м").fixed_decimals(0));
            });
            prop_row(ui, "Вплетение в туман неба", |ui| {
                ui.add(egui::Slider::new(&mut env.clouds.sky_fog_influence, 0.0..=1.0).fixed_decimals(2));
            });
            prop_row(ui, "Гряды / Прогалы", |ui| {
                ui.horizontal(|ui| {
                    ui.add(egui::Slider::new(&mut env.clouds.gap_streaks, 0.0..=1.0).prefix("Полосы: ").fixed_decimals(2));
                    ui.add(egui::Slider::new(&mut env.clouds.gap_contrast, 0.0..=1.0).prefix("Контраст: ").fixed_decimals(2));
                });
            });
            prop_row(ui, "Зернистость (Мелкость)", |ui| {
                ui.add(egui::Slider::new(&mut env.clouds.grain_scale, 0.5..=6.0).fixed_decimals(2));
            });
            prop_row(ui, "Прозрачность зерна", |ui| {
                ui.add(egui::Slider::new(&mut env.clouds.grain_opacity, 0.05..=1.0).fixed_decimals(2));
            });


            ui.add_space(8.0);

           /* ui.collapsing("📋 Текущая конфигурация облаков", |ui| {
                match serde_json::to_string_pretty(&env.clouds) {
                    Ok(json) => {
                        let mut display = json;

                        ui.add(
                            egui::TextEdit::multiline(&mut display)
                            .font(egui::TextStyle::Monospace)
                            .desired_width(f32::INFINITY)
                            .desired_rows(20)
                            .interactive(false),
                        );
                    }
                    Err(err) => {
                        ui.colored_label(
                            egui::Color32::RED,
                            format!("Ошибка сериализации: {err}"),
                        );
                    }
                }
            });*/

        });
    });

    // 5. Ветер, Туман и Грозы
    section_header(ui, "💨 Ветер, туман и грозы", "env_weather_fx", true, |ui| {
        prop_grid(ui, "grid_env_wind", |ui| {
            prop_row(ui, "Направление ветра", |ui| {
                ui.add(egui::Slider::new(&mut env.wind_direction_deg, 0.0..=360.0).suffix("°").fixed_decimals(0));
            });
            prop_row(ui, "Скорость ветра", |ui| {
                ui.add(egui::Slider::new(&mut env.wind_speed, 0.0..=60.0).suffix(" м/с").fixed_decimals(1));
            });
            prop_row(ui, "Порывы ветра", |ui| {
                ui.add(egui::Slider::new(&mut env.wind_gust_strength, 0.0..=1.5).fixed_decimals(2));
            });
            prop_row(ui, "Плотность тумана", |ui| {
                ui.add(egui::DragValue::new(&mut env.fog_density).speed(0.00005).range(0.0..=0.02).max_decimals(5));
            });
            prop_row(ui, "Частота молний", |ui| {
                ui.horizontal(|ui| {
                    ui.add(egui::Slider::new(&mut env.lightning_frequency, 0.0..=1.0).fixed_decimals(2));
                    if ui.button("⚡ Вспышка").clicked() {
                        runtime.lightning_world_pos = DVec3::new(
                            cam_world_pos.x + 1500.0,
                            (env.clouds.altitude + env.clouds.thickness * 0.4) as f64,
                            cam_world_pos.z + 1500.0,
                        );
                        runtime.lightning_flash = 1.0;
                        runtime.lightning_timer = 0.0;
                    }
                });
            });
            prop_row(ui, "Дождь / Снег", |ui| {
                ui.horizontal(|ui| {
                    ui.add(egui::Slider::new(&mut env.rain_intensity, 0.0..=1.0).prefix("🌧 ").fixed_decimals(2));
                    ui.add(egui::Slider::new(&mut env.snow_intensity, 0.0..=1.0).prefix("❄ ").fixed_decimals(2));
                });
            });
            prop_row(ui, "Влажность / Снег", |ui| {
                ui.horizontal(|ui| {
                    ui.add(egui::Slider::new(&mut env.surface_wetness, 0.0..=1.0).prefix("💧 ").fixed_decimals(2));
                    ui.add(egui::Slider::new(&mut env.snow_coverage, 0.0..=1.0).prefix("🏔 ").fixed_decimals(2));
                });
            });
        });
    });
}

fn feature_row(ui: &mut egui::Ui, label: &str, toggle: &mut FeatureToggle) {
    ui.checkbox(&mut toggle.enabled, label);
    ui.add_enabled(
        toggle.enabled,
        egui::Slider::new(&mut toggle.quality, 0.0..=1.0).show_value(false),
    );
    let tier = if !toggle.enabled {
        "Выкл"
    } else if toggle.quality < 0.25 {
        "Low"
    } else if toggle.quality < 0.6 {
        "Med"
    } else if toggle.quality < 0.85 {
        "High"
    } else {
        "Ultra"
    };
    ui.weak(tier);
    ui.end_row();
}

fn section_header(
    ui: &mut egui::Ui,
    title: &str,
    id_salt: &str,
    default_open: bool,
    add_body: impl FnOnce(&mut egui::Ui),
) {
    egui::CollapsingHeader::new(RichText::new(title).strong().color(MonuPalette::TEXT_PRIMARY))
        .id_salt(id_salt)
        .default_open(default_open)
        .show(ui, |ui| {
            ui.add_space(2.0);
            add_body(ui);
            ui.add_space(4.0);
        });
    ui.add_space(2.0);
}

fn prop_grid(ui: &mut egui::Ui, id: &str, add_rows: impl FnOnce(&mut egui::Ui)) {
    egui::Grid::new(id)
        .num_columns(2)
        .spacing([12.0, 6.0])
        .min_col_width(115.0)
        .show(ui, add_rows);
}

fn prop_row(ui: &mut egui::Ui, label: &str, add_widget: impl FnOnce(&mut egui::Ui)) {
    ui.label(RichText::new(label).color(MonuPalette::TEXT_MUTED));
    add_widget(ui);
    ui.end_row();
}

