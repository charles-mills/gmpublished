use vformats::Limits;
use vformats::mdl::{MdlError, ModelData, assemble_lossy, parse_mdl, parse_vtx, parse_vvd};

pub fn load_model(mdl: &[u8], vvd: &[u8], vtx: &[u8]) -> Result<ModelData, MdlError> {
    let limits = Limits::default();
    let mdl = parse_mdl(mdl, &limits)?;
    let vvd = parse_vvd(vvd, &limits)?;
    let vtx = parse_vtx(vtx, &limits)?;
    let read = assemble_lossy(&mdl, &vvd, &vtx)?;
    if read.stats.total() > 0 {
        log::debug!(
            "model assembly sanitized structures: {:?}",
            read.stats.sanitized
        );
    }
    Ok(read.model)
}
