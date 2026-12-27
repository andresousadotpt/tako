use std::sync::Arc;

use rmcp::model::{
    CallToolRequestParams, CallToolResponse, DiscoverResult, Implementation,
    InitializeRequestParams, InitializeResult, ListToolsResult, PaginatedRequestParams,
    ServerCapabilities, ServerConfig,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData, RoleServer, ServerHandler};
use tako_protocol::VERSION;

use super::token::Grant;
use super::{SERVER_NAME, tools};
use crate::daemon::Daemon;

#[derive(Clone)]
pub struct Caller(pub Arc<Grant>);

#[derive(Clone)]
pub struct TakoServer {
    daemon: Arc<Daemon>,
}

impl TakoServer {
    pub fn new(daemon: Arc<Daemon>) -> TakoServer {
        TakoServer { daemon }
    }
}

fn caller(context: &RequestContext<RoleServer>) -> Result<Arc<Grant>, ErrorData> {
    context
        .extensions
        .get::<http::request::Parts>()
        .and_then(|parts| parts.extensions.get::<Caller>())
        .map(|caller| Arc::clone(&caller.0))
        .ok_or_else(|| ErrorData::invalid_request("The request has no MCP token.", None))
}

fn with_context(info: ServerConfig, grant: &Grant) -> ServerConfig {
    info.with_instructions(grant.context.clone())
}

impl ServerHandler for TakoServer {
    fn get_info(&self) -> ServerConfig {
        let capabilities = ServerCapabilities::builder().enable_tools().build();
        ServerConfig::new(capabilities).with_server_info(Implementation::new(SERVER_NAME, VERSION))
    }

    async fn initialize(
        &self,
        request: InitializeRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<InitializeResult, ErrorData> {
        let grant = caller(&context)?;
        context.peer.set_peer_info(request.clone());
        let info = self.negotiate_initialize(&request)?;
        Ok(with_context(info, &grant))
    }

    async fn discover(
        &self,
        context: RequestContext<RoleServer>,
    ) -> Result<DiscoverResult, ErrorData> {
        let grant = caller(&context)?;
        let versions = self.supported_protocol_versions().into_owned();
        let info = with_context(self.get_info(), &grant);
        Ok(DiscoverResult::from_server_info(versions, info))
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        let grant = caller(&context)?;
        Ok(ListToolsResult::with_all_items(tools::list(
            &self.daemon,
            &grant,
        )))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let grant = caller(&context)?;
        let daemon = Arc::clone(&self.daemon);
        let result = tools::call(daemon, &grant.arm, &request.name, request.arguments).await;
        Ok(result.into())
    }
}
