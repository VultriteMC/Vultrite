use crate::command::context::command_context::CommandContext;
use crate::command::context::command_source::CommandSource;

pub use vultrite_command::node::*;

pub mod attached {
    pub use vultrite_command::node::attached::*;
    pub type AttachedNode =
        vultrite_command::node::attached::AttachedNode<crate::command::CommandSource>;
    pub type RootAttachedNode =
        vultrite_command::node::attached::RootAttachedNode<crate::command::CommandSource>;
    pub type LiteralAttachedNode =
        vultrite_command::node::attached::LiteralAttachedNode<crate::command::CommandSource>;
    pub type CommandAttachedNode =
        vultrite_command::node::attached::CommandAttachedNode<crate::command::CommandSource>;
    pub type ArgumentAttachedNode =
        vultrite_command::node::attached::ArgumentAttachedNode<crate::command::CommandSource>;
}

pub mod detached {
    pub use vultrite_command::node::detached::*;
    pub type DetachedNode =
        vultrite_command::node::detached::DetachedNode<crate::command::CommandSource>;
    pub type LiteralDetachedNode =
        vultrite_command::node::detached::LiteralDetachedNode<crate::command::CommandSource>;
    pub type CommandDetachedNode =
        vultrite_command::node::detached::CommandDetachedNode<crate::command::CommandSource>;
    pub type ArgumentDetachedNode =
        vultrite_command::node::detached::ArgumentDetachedNode<crate::command::CommandSource>;
}

pub mod tree {
    pub use vultrite_command::node::tree::*;
    pub type Tree = vultrite_command::node::tree::Tree<crate::command::CommandSource>;
}

pub mod dispatcher {
    pub use vultrite_command::dispatcher::*;
    pub type CommandDispatcher =
        vultrite_command::dispatcher::CommandDispatcher<crate::command::CommandSource>;
}

pub type Command = vultrite_command::node::Command<CommandSource>;
pub type Requirement = vultrite_command::node::Requirement<CommandSource>;
pub type Requirements = vultrite_command::node::Requirements<CommandSource>;
pub type RedirectModifier = vultrite_command::node::RedirectModifier<CommandSource>;
pub type RedirectModifierResult = vultrite_command::node::RedirectModifierResult<CommandSource>;
pub type RedirectModifierExecutor = vultrite_command::node::RedirectModifierExecutor<CommandSource>;

/// A struct implementing this trait is able to run with a given context.
pub trait CommandExecutor: Sync + Send {
    /// Executes this executor for a command.
    fn execute(&self, context: &CommandContext) -> vultrite_command::node::CommandExecutorResult;
}

pub struct CommandExecutorAdapter<T>(pub T);

impl<T: CommandExecutor> vultrite_command::node::CommandExecutor<CommandSource>
    for CommandExecutorAdapter<T>
{
    fn execute(
        &self,
        context: &vultrite_command::context::command_context::CommandContext<'_, CommandSource>,
    ) -> vultrite_command::node::CommandExecutorResult {
        self.0.execute(context)
    }
}

pub struct ArcCommandExecutorAdapter(pub std::sync::Arc<dyn CommandExecutor>);

impl vultrite_command::node::CommandExecutor<CommandSource> for ArcCommandExecutorAdapter {
    fn execute(
        &self,
        context: &vultrite_command::context::command_context::CommandContext<'_, CommandSource>,
    ) -> vultrite_command::node::CommandExecutorResult {
        self.0.execute(context)
    }
}
