// SPDX-FileCopyrightText: Copyright (c) 2026 NVIDIA CORPORATION & AFFILIATES. All rights reserved.
// SPDX-License-Identifier: Apache-2.0
// Modified in smlib-rs, not part of an NVIDIA release: the changes are in this repository's git history.

/**********************************************************************
FILE NAME: SmFillets.h

PURPOSE: 
    Contains popular, high level "C" type functions for filleting.

GENERAL NOTES: 
    High level functions may assume some input parameters 
    for ease of use. For maximum flexibility, related functions 
    can be found in SmPrimitiveCreation
**********************************************************************/


#ifndef __SmApiFillets_H__
#define __SmApiFillets_H__

#ifndef __SmApiTypes_H__
#include <SmApiTypes.h>
#endif

SMAPI_EXPORT SmApiStatus SmApiChamferFillet(                                           
    SmBrep*  pBrep,                         ///< [in/out]: Pointer to brep                                                     <br>
    double  dRadius                         ///< [in ]: Chamfer width across the chamfer face, not the setback along each face <br>
);

SMAPI_EXPORT SmApiStatus SmApiCircularFillet( 
    SmBrep*  pBrep,                         ///< [in/out]: Pointer to brep                                             <br>
    double  dRadius                         ///< [in ]: Radius of circular fillet                                      <br>
);

SMAPI_EXPORT SmApiStatus SmApiRemoveFillet( 
    SmBrep*  pBrep                         ///< [in/out]: Pointer to brep                                             <br>
);

SMAPI_EXPORT SmApiStatus SmApiRemoveFilletFaces(
    SmBrep*                  pBrep,        ///< [in/out]: Pointer to brep                                             <br>
    const SmTArray<SmFace*>& rFaces,       ///< [in]: Fillet faces of pBrep to remove                                 <br>
    SmTArray<ULONG>&         rRemoved      ///< [out]: Indices of the faces removed                                   <br>
);

SMAPI_EXPORT SmApiStatus SmApiDeleteFaces(
    SmBrep*                  pBrep,        ///< [in/out]: Pointer to brep                                             <br>
    const SmTArray<SmFace*>& rFaces        ///< [in]: Faces of pBrep to remove, the faces around them extended over them <br>
);

#endif
