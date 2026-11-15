//! Tools the model may call.

use rig::rig_tool;
use rig::tool::ToolExecutionError;

#[rig_tool(description = "Get the required package", required(id))]
pub async fn get_package(id: i16) -> Result<String, ToolExecutionError> {
    let res = if id % 2 == 0 {
        "Package message: 'We are all even'"
    } else if id == 67 {
        "Package message: Visit"
    } else {
        "No package for you"
    };

    Ok(res.to_string())
}
