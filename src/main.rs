#![cfg_attr(
    not(debug_assertions),
    windows_subsystem = "windows" // hide console window on Windows in release
)]

use eframe::egui;
use chrono::NaiveDateTime;
use std::thread;
use std::sync::mpsc::{self, Receiver};

#[derive(Debug, Clone)]
enum ProcessMessage {
    Progress { processed: usize, filtered: usize, total: Option<usize> },
    Status(String),
    Completed { processed: usize, filtered: usize },
    Error(String),
}

struct LogFilterApp {
    start_time: String,
    end_time: String,
    input_file: String,
    output_file: String,
    status_message: String,
    is_processing: bool,
    progress: f32,
    total_lines: Option<usize>,
    processed_lines: usize,
    filtered_lines: usize,
    receiver: Option<Receiver<ProcessMessage>>,
    show_error_popup: bool,
    error_message: String,
}

impl Default for LogFilterApp {
    fn default() -> Self {
        Self {
            start_time: "2025-05-28 09:00:00".to_string(),
            end_time: "2025-05-28 18:00:00".to_string(),
            input_file: String::new(),
            output_file: "filtered_log.txt".to_string(),
            status_message: "准备就绪".to_string(),
            is_processing: false,
            progress: 0.0,
            total_lines: None,
            processed_lines: 0,
            filtered_lines: 0,
            receiver: None,
            show_error_popup: false,
            error_message: String::new(),
        }
    }
}

impl LogFilterApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        // 设置中文字体
        let mut fonts = egui::FontDefinitions::default();

        // 尝试多个可能的字体路径
        let font_paths = vec![
            "src/STSong.ttf",
            "./src/STSong.ttf",
            "../src/STSong.ttf",
            "log_filter/src/STSong.ttf",
        ];

        let mut font_loaded = false;
        for font_path in font_paths {
            if let Ok(font_data) = std::fs::read(font_path) {
                fonts.font_data.insert(
                    "stsong".to_owned(),
                    egui::FontData::from_owned(font_data),
                );
                font_loaded = true;
                println!("成功加载字体: {}", font_path);
                break;
            }
        }

        if font_loaded {
            // 设置字体优先级 - 将中文字体放在最前面
            fonts
                .families
                .entry(egui::FontFamily::Proportional)
                .or_default()
                .insert(0, "stsong".to_owned());

            fonts
                .families
                .entry(egui::FontFamily::Monospace)
                .or_default()
                .insert(0, "stsong".to_owned());
        } else {
            println!("警告: 无法加载STSong字体文件");
        }

        cc.egui_ctx.set_fonts(fonts);

        Self::default()
    }

    fn show_error_popup(&mut self, message: &str) {
        self.error_message = message.to_string();
        self.show_error_popup = true;
    }

    fn start_processing(&mut self) {
        // 验证输入不为空
        if self.start_time.trim().is_empty() {
            self.show_error_popup("请输入起始时间");
            return;
        }
        if self.end_time.trim().is_empty() {
            self.show_error_popup("请输入结束时间");
            return;
        }
        if self.input_file.trim().is_empty() {
            self.show_error_popup("请输入日志文件名");
            return;
        }
        if self.output_file.trim().is_empty() {
            self.show_error_popup("请输入输出文件名");
            return;
        }

        // 检查输入文件是否存在
        if !std::path::Path::new(&self.input_file.trim()).exists() {
            self.show_error_popup(&format!("输入文件不存在: {}\n请检查文件名和路径是否正确", self.input_file.trim()));
            return;
        }

        // 解析时间 - 支持秒级精度
        let start_time = match self.parse_user_time(&self.start_time.trim()) {
            Ok(time) => time,
            Err(e) => {
                self.show_error_popup(&format!("起始时间格式错误: {}\n请使用格式：YYYY-MM-DD HH:MM:SS", e));
                return;
            }
        };

        let end_time = match self.parse_user_time(&self.end_time.trim()) {
            Ok(time) => time,
            Err(e) => {
                self.show_error_popup(&format!("结束时间格式错误: {}\n请使用格式：YYYY-MM-DD HH:MM:SS", e));
                return;
            }
        };

        if start_time >= end_time {
            self.show_error_popup("起始时间必须早于结束时间");
            return;
        }

        // 重置进度状态
        self.is_processing = true;
        self.progress = 0.0;
        self.total_lines = None;
        self.processed_lines = 0;
        self.filtered_lines = 0;

        // 创建通道
        let (sender, receiver) = mpsc::channel();
        self.receiver = Some(receiver);

        // 克隆需要的数据
        let input_file = self.input_file.trim().to_string();
        let output_file = self.output_file.trim().to_string();

        // 启动后台线程
        thread::spawn(move || {
            process_log_async(sender, input_file, output_file, start_time, end_time);
        });

        self.status_message = "🔄 正在处理日志文件...".to_string();
    }

    fn parse_user_time(&self, time_str: &str) -> Result<NaiveDateTime, chrono::ParseError> {
        // 优先尝试秒级格式：YYYY-MM-DD HH:MM:SS
        if time_str.matches(':').count() == 2 {
            // 已经包含秒数
            NaiveDateTime::parse_from_str(time_str, "%Y-%m-%d %H:%M:%S")
        } else if time_str.matches(':').count() == 1 {
            // 只有小时:分钟，添加秒数
            let full_time = format!("{}:00", time_str);
            NaiveDateTime::parse_from_str(&full_time, "%Y-%m-%d %H:%M:%S")
        } else {
            // 格式不正确，尝试解析一个明显错误的格式来产生错误
            NaiveDateTime::parse_from_str(time_str, "%Y-%m-%d %H:%M:%S")
        }
    }

    fn update_progress(&mut self) {
        let mut should_clear_receiver = false;

        if let Some(receiver) = &self.receiver {
            while let Ok(message) = receiver.try_recv() {
                match message {
                    ProcessMessage::Progress { processed, filtered, total } => {
                        self.processed_lines = processed;
                        self.filtered_lines = filtered;
                        if let Some(t) = total {
                            self.total_lines = Some(t);
                            self.progress = processed as f32 / t as f32;
                        } else {
                            // 没有总数时，使用循环进度
                            self.progress = (processed % 10000) as f32 / 10000.0;
                        }
                    }
                    ProcessMessage::Status(status) => {
                        self.status_message = status;
                    }
                    ProcessMessage::Completed { processed, filtered } => {
                        self.is_processing = false;
                        self.progress = 1.0;
                        self.processed_lines = processed;
                        self.filtered_lines = filtered;
                        self.status_message = format!("✅ 处理完成！共处理 {} 行，筛选出 {} 行数据", processed, filtered);
                        should_clear_receiver = true;
                    }
                    ProcessMessage::Error(error) => {
                        self.is_processing = false;
                        self.status_message = format!("❌ {}", error);
                        should_clear_receiver = true;
                    }
                }
            }
        }

        if should_clear_receiver {
            self.receiver = None;
        }
    }
}

fn process_log_async(
    sender: mpsc::Sender<ProcessMessage>,
    input_file: String,
    output_file: String,
    start_time: NaiveDateTime,
    end_time: NaiveDateTime,
) {
    use std::fs::{File, OpenOptions};
    use std::io::{BufRead, BufReader, Write};

    // 打开输入文件
    let input_file_handle = match File::open(&input_file) {
        Ok(file) => file,
        Err(e) => {
            let _ = sender.send(ProcessMessage::Error(format!("无法打开输入文件 '{}': {}", input_file, e)));
            return;
        }
    };

    // 创建输出文件
    let mut output_file_handle = match OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(&output_file)
    {
        Ok(file) => file,
        Err(e) => {
            let _ = sender.send(ProcessMessage::Error(format!("无法创建输出文件 '{}': {}", output_file, e)));
            return;
        }
    };

    let reader = BufReader::new(input_file_handle);
    let mut processed_lines = 0;
    let mut filtered_lines = 0;

    for line_result in reader.lines() {
        let line = match line_result {
            Ok(line) => line,
            Err(e) => {
                let _ = sender.send(ProcessMessage::Error(format!("读取文件时出错: {}", e)));
                return;
            }
        };

        processed_lines += 1;

        // 每1000行发送一次进度更新
        if processed_lines % 1000 == 0 {
            let _ = sender.send(ProcessMessage::Progress {
                processed: processed_lines,
                filtered: filtered_lines,
                total: None,
            });
        }

        // 跳过空行
        if line.trim().is_empty() {
            continue;
        }

        // 尝试从行首提取时间戳 - 针对CSV格式优化
        let timestamp_str = if let Some(comma_part) = line.split(',').next() {
            comma_part.trim().to_string()
        } else if let Some(first_part) = line.split_whitespace().take(2).collect::<Vec<&str>>().get(0..2) {
            if first_part.len() >= 2 {
                format!("{} {}", first_part[0], first_part[1])
            } else if first_part.len() == 1 {
                first_part[0].to_string()
            } else {
                continue;
            }
        } else {
            continue;
        };

        // 尝试解析时间戳
        let parsed_time = if timestamp_str.contains('.') {
            NaiveDateTime::parse_from_str(&timestamp_str, "%Y-%m-%d %H:%M:%S%.f")
                .or_else(|_| NaiveDateTime::parse_from_str(&timestamp_str, "%Y-%m-%d %H:%M:%S%.3f"))
                .or_else(|_| NaiveDateTime::parse_from_str(&timestamp_str, "%Y-%m-%d %H:%M:%S%.6f"))
        } else {
            NaiveDateTime::parse_from_str(&timestamp_str, "%Y-%m-%d %H:%M:%S")
        };

        if let Ok(timestamp) = parsed_time {
            // 如果时间超过结束时间，由于日志是按时间排序的，可以直接停止处理
            if timestamp > end_time {
                let _ = sender.send(ProcessMessage::Status("⏹️ 已超过结束时间，停止处理".to_string()));
                break;
            }

            // 如果时间在范围内，写入输出文件
            if timestamp >= start_time {
                if let Err(e) = writeln!(output_file_handle, "{}", line) {
                    let _ = sender.send(ProcessMessage::Error(format!("写入输出文件时出错: {}", e)));
                    return;
                }
                filtered_lines += 1;
            }
        }
    }

    // 发送完成消息
    let _ = sender.send(ProcessMessage::Completed {
        processed: processed_lines,
        filtered: filtered_lines,
    });
}

impl eframe::App for LogFilterApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // 更新进度
        self.update_progress();

        // 如果正在处理，请求重绘以保持UI响应
        if self.is_processing {
            ctx.request_repaint();
        }

        // 显示错误弹窗
        if self.show_error_popup {
            egui::Window::new("❌ 错误")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space(10.0);
                        ui.label(&self.error_message);
                        ui.add_space(15.0);

                        if ui.add_sized([80.0, 30.0], egui::Button::new("确定")).clicked() {
                            self.show_error_popup = false;
                            self.error_message.clear();
                        }
                        ui.add_space(10.0);
                    });
                });
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.vertical_centered(|ui| {
                ui.heading("📋 日志时间过滤器");
            });
            ui.add_space(20.0);

            egui::Grid::new("input_grid")
                .num_columns(2)
                .spacing([40.0, 8.0])
                .show(ui, |ui| {
                    ui.label("⏰ 起始时间:");
                    ui.text_edit_singleline(&mut self.start_time);
                    ui.end_row();

                    ui.label("⏰ 结束时间:");
                    ui.text_edit_singleline(&mut self.end_time);
                    ui.end_row();

                    ui.label("📁 输入文件名:");
                    ui.text_edit_singleline(&mut self.input_file);
                    ui.end_row();

                    ui.label("💾 输出文件名:");
                    ui.text_edit_singleline(&mut self.output_file);
                    ui.end_row();
                });

            ui.add_space(20.0);

            ui.horizontal(|ui| {
                let button_enabled = !self.is_processing;
                ui.add_enabled_ui(button_enabled, |ui| {
                    if ui.add_sized([120.0, 30.0], egui::Button::new("🚀 开始处理")).clicked() {
                        self.start_processing();
                    }
                });

                ui.add_space(10.0);

                if ui.add_sized([100.0, 30.0], egui::Button::new("🧹 清空状态")).clicked() {
                    self.status_message = "✅ 准备就绪".to_string();
                    self.is_processing = false;
                    self.progress = 0.0;
                    self.total_lines = None;
                    self.processed_lines = 0;
                    self.filtered_lines = 0;
                    self.receiver = None;
                    self.show_error_popup = false;
                    self.error_message.clear();
                }
            });

            // 显示进度条
            if self.is_processing || self.progress > 0.0 {
                ui.add_space(15.0);
                ui.label("📈 处理进度:");

                let progress_bar = egui::ProgressBar::new(self.progress)
                    .show_percentage()
                    .animate(self.is_processing);
                ui.add(progress_bar);

                if let Some(total) = self.total_lines {
                    ui.label(format!("已处理: {} / {} 行，已筛选: {} 行",
                        self.processed_lines, total, self.filtered_lines));
                } else {
                    ui.label(format!("已处理: {} 行，已筛选: {} 行",
                        self.processed_lines, self.filtered_lines));
                }
            }

            ui.add_space(15.0);
            ui.separator();
            ui.add_space(10.0);

            ui.label("📊 状态信息:");
            ui.colored_label(
                if self.status_message.contains("完成") {
                    egui::Color32::from_rgb(0, 150, 0)
                } else if self.status_message.contains("错误") {
                    egui::Color32::from_rgb(200, 0, 0)
                } else {
                    egui::Color32::from_rgb(0, 100, 200)
                },
                &self.status_message
            );

            ui.add_space(15.0);
            ui.separator();
            ui.add_space(10.0);

            ui.label("📖 使用说明:");
            ui.label("• 时间格式: YYYY-MM-DD HH:MM:SS (如: 2025-05-28 09:00:20)");
            ui.label("• 支持分钟输入: YYYY-MM-DD HH:MM (自动补充:00秒)");
            ui.label("• 日志支持毫秒格式: YYYY-MM-DD HH:MM:SS.fff");
            ui.label("• 输入文件路径相对于当前目录");
            ui.label("• 输出文件将保存在当前目录");
            ui.label("• 程序利用日志时间排序特性，超过结束时间自动停止");
            ui.label("• 时间过滤精确到秒级，提供更精准的时间控制");
        });
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([650.0, 500.0])
            .with_min_inner_size([500.0, 400.0])
            .with_resizable(true),
        ..Default::default()
    };

    eframe::run_native(
        "📋 日志时间过滤器",
        options,
        Box::new(|cc| Ok(Box::new(LogFilterApp::new(cc)))),
    )
}
