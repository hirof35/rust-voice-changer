use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use eframe::egui;
use egui_plot::{Line, Plot, PlotPoints};
use ringbuf::{HeapRb, Rb};
use std::sync::{Arc, Mutex};

// GUIとオーディオスレッド間で共有するパラメータ
struct ControlParams {
    pitch: f32,
    reverb: f32,
}

struct VoiceChangerApp {
    params: Arc<Mutex<ControlParams>>,
    is_recording: bool,
    visualizer_data: Arc<Mutex<Vec<f32>>>,
}

impl VoiceChangerApp {
    fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        let visualizer_data = Arc::new(Mutex::new(vec![0.0; 1024]));
        let params = Arc::new(Mutex::new(ControlParams {
            pitch: 0.0,
            reverb: 0.1,
        }));

        // オーディオスレッドを起動
        let audio_visualizer_ptr = Arc::clone(&visualizer_data);
        let audio_params_ptr = Arc::clone(&params);
        std::thread::spawn(move || {
            spawn_audio_thread(audio_visualizer_ptr, audio_params_ptr);
        });

        Self {
            params,
            is_recording: false,
            visualizer_data,
        }
    }
}

impl eframe::App for VoiceChangerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("Rust Voice Changer Pro");

            // --- 波形表示 ---
            let plot_data = {
                let data = self.visualizer_data.lock().unwrap();
                let points: PlotPoints = data.iter().enumerate()
                    .map(|(i, &v)| [i as f64, v as f64])
                    .collect();
                points
            };
                        Plot::new("Waveform")
                .view_aspect(2.0)
                .include_y(-0.5)
                .include_y(0.5)
                .show_axes([false, false])
                .show_grid([false, false])
                .show(ui, |plot_ui| {
                    plot_ui.line(Line::new(plot_data));
                });
            // --- コントロール ---
            let mut params = self.params.lock().unwrap();
            ui.separator();
            ui.add(egui::Slider::new(&mut params.pitch, -12.0..=12.0).text("Pitch (Semitones)"));
            ui.add(egui::Slider::new(&mut params.reverb, 0.0..=1.0).text("Reverb / Vol"));
            
            ui.horizontal(|ui| {
                if ui.button(if self.is_recording { "Stop Recording" } else { "Start Recording" }).clicked() {
                    self.is_recording = !self.is_recording;
                }
            });
        });
        
        ctx.request_repaint();
    }
}

fn spawn_audio_thread(visualizer_data: Arc<Mutex<Vec<f32>>>, params: Arc<Mutex<ControlParams>>) {
    let host = cpal::default_host();
    let input_dev = host.default_input_device().expect("No input");
    let output_dev = host.default_output_device().expect("No output");
    
    // 入出力の共通設定を取得
    let config: cpal::StreamConfig = input_dev.default_input_config().unwrap().into();

    // リングバッファ（レイテンシ短縮のためサイズを調整）
    let ring = HeapRb::<f32>::new(8192);
    let (mut producer, mut consumer) = ring.split();

    // --- 入力ストリーム ---
    let input_stream = input_dev.build_input_stream(
        &config,
        move |data: &[f32], _| {
            let _ = producer.push_slice(data); 
            if let Ok(mut v) = visualizer_data.lock() {
                let len = v.len().min(data.len());
                v[..len].copy_from_slice(&data[..len]);
            }
        },
        err_fn,
        None
    ).unwrap();

    // --- 出力ストリーム ---
    let output_stream = output_dev.build_output_stream(
        &config,
        move |data: &mut [f32], _| {
            // スライダーの値を取得
            let current_vol = params.lock().unwrap().reverb; 

            for sample in data.iter_mut() {
                // バッファから音を取り出し、音量を掛けて出力
                let raw_sample = consumer.pop().unwrap_or(0.0);
                *sample = raw_sample * current_vol; 
            }
        },
        err_fn,
        None
    ).unwrap();

    input_stream.play().unwrap();
    output_stream.play().unwrap();

    // スレッド維持
    loop { std::thread::sleep(std::time::Duration::from_millis(100)); }
}

fn err_fn(err: cpal::StreamError) {
    eprintln!("Audio Stream Error: {}", err);
}

fn main() -> eframe::Result<()> {
    let native_options = eframe::NativeOptions::default();
    eframe::run_native(
        "Voice Changer",
        native_options,
        Box::new(|cc| Box::new(VoiceChangerApp::new(cc))),
    )
}