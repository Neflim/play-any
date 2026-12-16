#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    play_any_lib::jump_list::set_app_user_model_id();
    if play_any_lib::jump_list::try_forward_to_running_instance() {
        return;
    }
    play_any_lib::run();
}
