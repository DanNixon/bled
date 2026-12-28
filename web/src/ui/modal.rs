//! Reusable confirmation modal for destructive actions.

use leptos::{ev::MouseEvent, prelude::*};

#[component]
pub fn ConfirmModal(
    show: RwSignal<bool>,
    #[prop(into)] title: String,
    #[prop(into)] message: Signal<String>,
    on_confirm: UnsyncCallback<()>,
) -> impl IntoView {
    view! {
        <Show when=move || show.get()>
            <div class="modal-backdrop" on:click=move |_| show.set(false)>
                <div class="modal" on:click=|ev: MouseEvent| ev.stop_propagation()>
                    <h3>{title.clone()}</h3>
                    <p>{move || message.get()}</p>
                    <div class="modal-actions">
                        <button class="btn-secondary" on:click=move |_| show.set(false)>
                            "Cancel"
                        </button>
                        <button
                            class="btn-danger"
                            on:click=move |_| {
                                show.set(false);
                                on_confirm.run(());
                            }
                        >
                            "Confirm"
                        </button>
                    </div>
                </div>
            </div>
        </Show>
    }
}
